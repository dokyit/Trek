// The web remote reads a link or image to a local path with spaces whole, as the Mac does
// (`site/remote/js/lenient-links.js`): the iCloud Drive case from 0.4.73, where
// `com~apple~CloudDocs` was struck through and the picture never showed.
//
//   node --test script/site/test/lenient-links.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Marked } from '../../../site/remote/vendor/marked.mjs';
import { lenientDestination, lenientLinks } from '../../../site/remote/js/lenient-links.js';

const ICLOUD = '/Users/tobias/Library/Mobile Documents/com~apple~CloudDocs/Trek bot characters/A wood (shipped).png';
const marked = new Marked({ gfm: true, breaks: false, extensions: [lenientLinks] });

test('an iCloud image path with spaces and (shipped) is one image', () => {
  const out = marked.parse(`![Wooden toys](${ICLOUD})`);
  assert.match(out, /<img /);
  assert.ok(out.includes('alt="Wooden toys"'), out);
  assert.ok(decodeURI(/src="([^"]+)"/.exec(out)[1]) === ICLOUD, out);
  assert.doesNotMatch(out, /<del>/);
});

test('links to such paths, titles, <…> and %20 forms', () => {
  assert.match(marked.parse(`[the toys](${ICLOUD} "Toys")`), /<a href="[^"]+" title="Toys">the toys<\/a>/);
  assert.match(marked.parse('![x](</a/b c.png>)'), /<img src="\/a\/b%20c.png"/);
  assert.match(marked.parse('![x](/a/b%20c.png)'), /<img src="\/a\/b%20c.png"/);
  assert.match(marked.parse('[site](https://example.com/a)'), /href="https:\/\/example.com\/a"/);
});

test('strikethrough still strikes, and code keeps its text', () => {
  assert.match(marked.parse('~~gone~~ and kept'), /<del>gone<\/del>/);
  const code = marked.parse(`\`![x](${ICLOUD})\``);
  assert.match(code, /<code>!\[x\]\(\/Users/);
  assert.doesNotMatch(code, /<img/);
});

test('only local paths with whitespace are read leniently', () => {
  assert.equal(lenientDestination('/a/b.png)'), null);
  assert.equal(lenientDestination('https://x.com/a b)'), null);
  assert.equal(lenientDestination('relative/a b.png)'), null);
  assert.equal(lenientDestination('/a/b c.png\n)'), null);
  assert.deepEqual(lenientDestination(`${ICLOUD}) more`), { dest: ICLOUD, title: null, end: ICLOUD.length + 1 });
});
