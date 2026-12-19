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
  assert.match(section, /href="#pricing"/);
  for (const view of ['threads', 'approval']) {
    for (const theme of ['light', 'dark']) {
      const name = view + '-' + theme + '.png';
      assert.ok(section.includes('iphone-' + name));
      assert.deepEqual(readFileSync(new URL('assets/img/ask/iphone-' + name, site)),
        readFileSync(new URL('../docs/assets/screenshots/iphone/' + name, site)));
    }
  }
});

test('the prices on the homepage, in its structured data and in llms.txt are the support page’s', () => {
  const prices = text => [...new Set(text.match(/\$\d+\.\d\d/g))].sort();
  const support = readFileSync(new URL('support/index.html', site), 'utf8');
  const says = prices(support);
  assert.equal(says.length, 3);
  const section = home.match(/<section class="pricing" id="pricing".*?<\/section>/s)[0];
  assert.deepEqual(prices(section), says);
  assert.match(section, /href="\/support\/#trek-plus"/);
  assert.ok(support.includes('id="trek-plus"'));
  for (const [amount, term] of section.replace(/<[^>]+>/g, '').matchAll(/\$[\d.]+ (a year|a month|once)/g)) {
    assert.ok(support.includes(amount), `the support page says ${amount} (${term})`);
  }
  const ld = [...home.matchAll(/<script type="application\/ld\+json">(.*?)<\/script>/gs)].map(m => JSON.parse(m[1]));
  const phone = ld.find(x => x['@type'] === 'MobileApplication');
  assert.deepEqual(phone.offers.filter(o => o.price !== '0').map(o => '$' + o.price).sort(), says);
  const cost = ld.find(x => x['@type'] === 'FAQPage').mainEntity.find(q => q.name === 'What does Trek cost?');
  assert.deepEqual(prices(cost.acceptedAnswer.text), says);
  assert.deepEqual(prices(readFileSync(new URL('llms.txt', site), 'utf8')), says);
});
