// What search engines and AI assistants read of each page in the sitemap: one H1, the words its
// source gives it at the top, markup whose words are on the page, and a link to it from another page.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const read = (path) => readFileSync(root + path, 'utf8').replaceAll('\r\n', '\n');
const plain = (html) => html.replace(/<[^>]+>/g, '').replace(/&#x27;|&#39;/g, "'").replace(/&quot;/g, '"')
  .replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&').replace(/\s+/g, ' ').trim();
const paths = [...read('site/sitemap.xml').matchAll(/<loc>https:\/\/trekdesktop\.com(.*?)<\/loc>/g)].map((m) => m[1]);
const pages = new Map(paths.map((path) => [path, read(`site${path}index.html`)]));
const main = (html) => html.slice(html.indexOf('<main'), html.lastIndexOf('</main>'));

test('every page has one H1, its own title and a description that fits a result', () => {
  assert.ok(pages.size > 40, `${pages.size} pages`);
  const titles = new Set();
  for (const [path, html] of pages) {
    assert.equal((html.match(/<h1[\s>]/g) || []).length, 1, `${path}: H1s`);
    titles.add(plain(/<title>(.*?)<\/title>/s.exec(html)[1]));
    const about = plain(/<meta name="description" content="([^"]*)"/.exec(html)[1]);
    assert.ok(about.length <= 160, `${path}: a description of ${about.length} characters`);
    assert.ok(html.includes(`<link rel="canonical" href="https://trekdesktop.com${path}">`), `${path}: canonical`);
  }
  assert.equal(titles.size, pages.size, 'two pages share a title');
});

test('a page opens with the heading and first lines its source gives', () => {
  for (const kind of ['features', 'guides', 'pages', 'docs']) {
    for (const file of readdirSync(`${root}script/site/ask/content/${kind}`)) {
      const m = JSON.parse(read(`script/site/ask/content/${kind}/${file}`).split('\n', 1)[0]);
      const path = kind === 'pages' ? `/${m.slug}/` : m.slug === 'start' ? '/docs/' : `/${kind}/${m.slug}/`;
      const html = main(pages.get(path));
      const top = plain(html.slice(html.indexOf('<h1')));
      assert.ok(top.startsWith(plain(m.h1)), `${path}: "${m.h1}"`);
      const lede = plain(m.lede ?? m.description);
      const at = top.indexOf(lede);
      assert.ok(at >= 0 && at <= plain(m.h1).length + 60, `${path}: its first lines, at ${at}`);
    }
  }
});

test('a link to a section in llms-full.txt names its page and a heading that is there', () => {
  let anchors = 0;
  for (const part of read('site/llms-full.txt').split('\n---\n\nURL: https://trekdesktop.com').slice(1)) {
    const path = part.slice(0, part.indexOf('\n'));
    for (const [, to, id] of part.matchAll(/\]\(https:\/\/trekdesktop\.com([^)#]*)#([^)]+)\)/g)) {
      assert.ok(pages.has(to), `${path}: a link to #${id} on "${to}", which is no page`);
      assert.ok(pages.get(to).includes(`id="${id}"`), `${path}: ${to} has no #${id}`);
      if (to === path) anchors++;
    }
  }
  assert.ok(anchors > 50, `${anchors} links within a page`);
});

test('the names, questions and answers in the markup are on the page', () => {
  for (const [path, html] of pages) {
    const words = plain(main(html));
    for (const [, json] of html.matchAll(/<script type="application\/ld\+json">(.*?)<\/script>/gs)) {
      for (const it of [JSON.parse(json)].flat()) {
        const type = it['@type'];
        const named = /^(WebPage|CollectionPage|HowTo)$/.test(type) ? [it.name] : /Article$/.test(type) ? [it.headline] : [];
        if (type === 'FAQPage') named.push(...it.mainEntity.flatMap((q) => [q.name, q.acceptedAnswer.text]));
        for (const name of named) assert.ok(words.includes(plain(name)), `${path}: ${type} "${name}"`);
      }
    }
  }
});

test('another page links to every page, outside its menus', () => {
  for (const path of paths) {
    if (['/', '/privacy/', '/terms/'].includes(path)) continue; // in every masthead or footer
    const from = [...pages].filter(([other, html]) => other !== path && 
      new RegExp(`href="${path}(#[^"]*)?"`).test(main(html).replace(/<nav[\s>].*?<\/nav>/gs, '')));
    assert.ok(from.length, `nothing links to ${path}`);
  }
});
