// OpenRouter's sign-in callback for Trek on iPhone and iPad: `site/_worker.js` answers
// `/auth/openrouter` by passing the code and state on to the app (`trek-openrouter://callback`),
// and nothing else.
//
//   node script/site/test/run.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import worker, { OPENROUTER_APP } from '../../../site/_worker.js';

const env = { ASSETS: { fetch: async () => new Response('asset', { status: 200 }) } };
const ask = (path, method = 'GET') => worker.fetch(new Request(`https://trekdesktop.com${path}`, { method }), env);

test('the code and state go on to the app', async () => {
  const res = await ask('/auth/openrouter?code=abc-123_X.y~z&state=s7');
  assert.equal(res.status, 302);
  assert.equal(res.headers.get('Location'), `${OPENROUTER_APP}?code=abc-123_X.y%7Ez&state=s7`);
  assert.equal(res.headers.get('Cache-Control'), 'no-store');
  assert.equal(res.headers.get('Referrer-Policy'), 'no-referrer');
});

test('with a trailing slash too', async () => {
  const res = await ask('/auth/openrouter/?code=c1&state=s1');
  assert.equal(res.headers.get('Location'), `${OPENROUTER_APP}?code=c1&state=s1`);
});

test('anything else is left behind', async () => {
  const res = await ask('/auth/openrouter?code=c1&state=s1&next=https://evil.example&x=1');
  assert.equal(res.headers.get('Location'), `${OPENROUTER_APP}?code=c1&state=s1`);
});

test('a value that is not plain is dropped', async () => {
  const res = await ask('/auth/openrouter?code=a%22%3E%3Cscript%3E&state=ok');
  assert.equal(res.headers.get('Location'), `${OPENROUTER_APP}?state=ok`);
});

test('a refusal (no code) still returns to the app, which says so', async () => {
  const res = await ask('/auth/openrouter');
  assert.equal(res.headers.get('Location'), OPENROUTER_APP);
});

test('other methods and addresses are the plain site', async () => {
  assert.equal((await ask('/auth/openrouter', 'POST')).status, 200);
  assert.equal(await (await ask('/auth/other')).text(), 'asset');
});

test('Pages runs the worker for the callback', () => {
  const routes = JSON.parse(readFileSync(new URL('../../../site/_routes.json', import.meta.url), 'utf8'));
  assert.ok(routes.include.includes('/auth/openrouter'));
  assert.ok(routes.include.includes('/auth/openrouter/'));
});
