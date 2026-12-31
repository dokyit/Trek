// A secret an agent asks for, given from the web remote: the words a row and a transcript show in
// place of "Enter it on this Mac", and the card itself in a real browser against the demo computer
// (skipped where there's none).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { held, refusal, shown, tidied, waiting } from '../../../site/remote/js/secret-words.js';
import { receive, state } from '../../../site/remote/js/model.js';
import { serve } from '../serve.mjs';
import { findChrome, openChrome } from './browser.mjs';

const notice = (id, text) => ({ id, kind: 'notice', text });

test('a row says what it needs, never "on this Mac"', () => {
  const ask = { request_id: 'r1', name: 'GITHUB_TOKEN', why: 'To push' };
  const row = { id: 't', needs: { kind: 'question', text: 'Needs GITHUB_TOKEN. Enter it on this PC.' }, secret: ask };
  assert.deepEqual(tidied(row).needs, { kind: 'question', text: 'Needs GITHUB_TOKEN' });
  assert.deepEqual(waiting(tidied(row)), ask);
  // A Trek before the request came along says the name alone: there's nothing to answer.
  const old = tidied({ ...row, secret: undefined });
  assert.deepEqual(waiting(old), { request_id: '', name: 'GITHUB_TOKEN', why: '' });
  assert.match(held(waiting(old), 'Codex'), /^Codex is waiting for GITHUB_TOKEN/);
  assert.match(held(ask, 'Codex'), /goes in the card/);
  // Anything else is left as it was.
  for (const text of ['Needs a rest. Enter it on this Mac.', 'Per IP, or per account too?']) {
    const other = { id: 't', needs: { kind: 'question', text } };
    assert.equal(tidied(other), other);
  }
  assert.equal(tidied(undefined), undefined);
});

test('the notice gives its place to the card, and is one quiet line after', () => {
  const said = { id: 'i1', kind: 'assistant', text: 'Needs GITHUB_TOKEN. Enter it on this Mac.' };
  const asked = [said, notice('i2', 'Needs GITHUB_TOKEN. Enter it on this Mac.')];
  assert.deepEqual(shown(asked, { name: 'GITHUB_TOKEN' }), [said]);
  const given = [notice('i2', 'Asked for GITHUB_TOKEN on this Mac.'), notice('i3', 'GITHUB_TOKEN saved for this session. The agent has its file’s path, not the value.')];
  assert.deepEqual(shown(given, null).map((i) => i.text), ['GITHUB_TOKEN given']);
  assert.deepEqual(shown([given[0]], null).map((i) => i.text), ['GITHUB_TOKEN not given']);
  // Asked twice, given the second time.
  assert.deepEqual(shown([given[0], ...given], null).map((i) => i.text), ['GITHUB_TOKEN not given', 'GITHUB_TOKEN given']);
  assert.deepEqual(shown([asked[1], given[1]], null).map((i) => i.text), ['GITHUB_TOKEN given'], 'its end was missed');
  const plain = [said, notice('i9', 'Stopped')];
  assert.equal(shown(plain, null), plain);
});

test('one answered while the page was away is one line', () => {
  const over = 'Asked for HUT_KEY on this Mac.';
  const saved = 'HUT_KEY saved for this session. The agent has its file’s path, not the value.';
  const item = (id, seq, text) => ({ ...notice(id, text), seq });
  // The computer's catching-up reply has the notices first, then the requests.
  const said = (...batches) => {
    state.transcripts.set('t', { items: [], index: new Map(), seq: 1, more: false });
    for (const items of batches) receive({ type: 'transcript', thread_id: 't', seq: 1, items });
    return shown(state.transcripts.get('t').items, null).map((i) => i.text);
  };
  assert.deepEqual(said([item('i1', 5, saved), item('rA', 6, over)]), ['HUT_KEY given']);
  // Declined, then asked for again and given: one of each.
  assert.deepEqual(said([item('i1', 9, saved), item('rA', 6, over), item('rB', 10, over)]).sort(), ['HUT_KEY given', 'HUT_KEY not given']);
  // Given before, and asked for again and declined while away: the old notice isn't its.
  assert.deepEqual(said([item('i1', 5, saved)], [item('rB', 10, over)]), ['HUT_KEY given', 'HUT_KEY not given']);
  assert.deepEqual(said([item('i1', 5, saved), item('rA', 6, over), item('rB', 10, over)]), ['HUT_KEY given', 'HUT_KEY not given']);
});

test('a refusal names the computer', () => {
  assert.equal(refusal('Trek on this Mac could not save it', 'W-Desk'), 'Trek on W-Desk could not save it');
  assert.equal(refusal('Trek on this Mac could not save it', 'Desk $&'), 'Trek on Desk $& could not save it');
});

const chrome = findChrome();

test('the card takes a secret once and keeps none of it', { skip: !chrome && 'no Chrome here', timeout: 120_000 }, async (t) => {
  const port = 8741;
  const site = await serve(port);
  t.after(() => site.close());
  const page = await openChrome(chrome);
  t.after(() => page.close());
  const secret = ['made', 'up', Math.random().toString(36).slice(2)].join('-');
  const until = async (what, expression) => {
    for (let i = 0; i < 100; i += 1) {
      if (await page.run(expression).catch(() => false)) return;
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.fail(`${what}: ${await page.run('document.body.innerText')}`);
  };
  const type = (selector, text) => `(() => { const el = document.querySelector(${JSON.stringify(selector)}); el.value = ${JSON.stringify(text)}; el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`;
  const tap = (text) => `(() => { const b = [...document.querySelectorAll('button')].find((b) => (b.textContent.trim() || b.ariaLabel) === ${JSON.stringify(text)}); b?.click(); return !!b; })()`;

  // The demo takes `?demo` out of its address as it starts, so it's opened from a page that stays.
  await page.go(`http://localhost:${port}/remote/iphone/`, 390, 'dark');
  await page.run(`location.assign('/remote/?demo')`);
  await until('the thread is listed', `document.body.innerText.includes('Needs SUMMIT_WEATHER_KEY')`);
  assert.ok(!(await page.run(`document.body.innerText.includes('this Mac')`)));
  await page.run(`[...document.querySelectorAll('button')].find((b) => b.textContent.includes('Daily weather')).click()`);
  await until('the card', `!!document.querySelector('.card.secret input[type=password]')`);

  // The message box is no way to send it: it's held back, and not kept as a draft.
  await page.run(type('textarea[aria-label=Message]', secret));
  await page.run(`document.querySelector('.composer-box .send').click()`);
  await until('held back', `document.body.innerText.includes('goes in the card')`);
  assert.equal(await page.run(`JSON.stringify(sessionStorage).includes(${JSON.stringify(secret)})`), false);
  await page.run(type('textarea[aria-label=Message]', ''));
  // Left there as it was, it goes with the card's: it can't be sent from there later.
  await page.run(type('textarea[aria-label=Message]', ` ${secret} `));

  // A paste that's read only after the field was cleared doesn't bring it back.
  await page.run(`navigator.clipboard.readText = () => new Promise((r) => { window.latePaste = r; })`);
  await page.run(tap('Paste'));
  await page.run(type('.card.secret input', 'x'));
  await until('a Clear button', tap('Clear'));
  await page.run(`window.latePaste(${JSON.stringify(secret)})`);
  await new Promise((r) => setTimeout(r, 300));
  assert.equal(await page.run(`document.querySelector('.card.secret input').value`), '');

  // And as a draft from before the card came up.
  await page.run(`sessionStorage.setItem('trek-remote-draft:t-weather', ${JSON.stringify(secret)})`);

  await page.run(type('.card.secret input', secret));
  await until('what was typed', `[...document.querySelectorAll('.card.secret button')].some((b) => b.ariaLabel === 'Show what you typed')`);
  assert.equal(await page.run(`document.body.innerText.includes(${JSON.stringify(secret)})`), false, 'hidden until the eye');
  await page.run(tap('Show what you typed'));
  await until('the eye', `document.querySelector('.secret-shown')?.textContent === ${JSON.stringify(secret)}`);
  await page.run(`[...document.querySelectorAll('.card.secret button')].find((b) => b.textContent === 'Send').click()`);
  await until('given', `document.body.innerText.includes('SUMMIT_WEATHER_KEY given')`);
  await until('the card is gone', `!document.querySelector('.card.secret')`);
  assert.equal(await page.run(`JSON.stringify(sessionStorage).includes(${JSON.stringify(secret)})`), false, 'the older draft went too');
  assert.equal(await page.run(`document.querySelector('textarea[aria-label=Message]').value`), '');
  await page.run(type('textarea[aria-label=Message]', 'Now the huts'));
  assert.equal(await page.run(`JSON.stringify(sessionStorage).includes('Now the huts')`), true, 'drafts are kept again');
  for (const where of ['document.documentElement.outerHTML', 'JSON.stringify(sessionStorage)', 'JSON.stringify(localStorage)', 'JSON.stringify(history.state)']) {
    assert.equal(await page.run(`${where}.includes(${JSON.stringify(secret)})`), false, where);
  }
});
