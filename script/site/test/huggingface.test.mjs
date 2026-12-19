// Trek's client at Hugging Face is a file on the site (site/.well-known/oauth-cimd). Its address
// is the client id the iPhone app sends, so what it says has to match that address and the app.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';

const site = new URL('../../../site/', import.meta.url);
const read = (path) => readFile(new URL(path, site), 'utf8');

test('the file says who Trek is, as a public app answering on this device', async () => {
  const client = JSON.parse(await read('.well-known/oauth-cimd'));
  assert.equal(client.client_id, 'https://trekdesktop.com/.well-known/oauth-cimd');
  assert.equal(client.client_name, 'Trek');
  assert.deepEqual(client.redirect_uris, ['http://127.0.0.1/callback']);
  assert.equal(client.token_endpoint_auth_method, 'none');
  assert.ok(!('client_secret' in client));
  await readFile(new URL(new URL(client.logo_uri).pathname.slice(1), site));
});

test('it is served as JSON, though its name has no ending', async () => {
  const rule = (await read('_headers')).split('/.well-known/oauth-cimd\n')[1].split('\n\n')[0];
  assert.match(rule, /Content-Type: application\/json/);
});
