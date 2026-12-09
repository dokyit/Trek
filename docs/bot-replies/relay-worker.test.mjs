import test from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import worker, { ReplyTopic } from './relay-worker.js';

function relay() {
  const topics = new Map();
  const env = { REPLIES: {
    idFromName: name => name,
    get(name) {
      if (!topics.has(name)) {
        const db = new DatabaseSync(':memory:');
        let alarm = null;
        const storage = {
          sql: { exec(sql, ...args) {
            const stmt = db.prepare(sql);
            const rows = stmt.columns().length ? stmt.all(...args) : (stmt.run(...args), []);
            return { one: () => rows[0], toArray: () => rows };
          } },
          getAlarm: async () => alarm,
          setAlarm: async at => { alarm = at; },
        };
        topics.set(name, new ReplyTopic({ storage }));
      }
      return topics.get(name);
    },
  } };
  const url = 'https://relay.example/trek-' + 'a'.repeat(32);
  return { topics, url, send: (path = url, init) => worker.fetch(new Request(path, init), env) };
}

test('ordered concurrent posts, pagination, topic isolation and restart', async () => {
  const r = relay();
  const replies = await Promise.all(Array.from({ length: 70 }, (_, i) => r.send(r.url, { method: 'POST', body: `answer ${i}` }).then(x => x.json())));
  assert.equal(new Set(replies.map(x => x.id)).size, 70);
  let after = '', messages = [];
  for (;;) {
    const response = await r.send(r.url + (after ? `?after=${after}` : ''));
    assert.equal(response.headers.get('cache-control'), 'no-store');
    const page = await response.json();
    assert.equal(page.schema, 'trek.bot-relay/1');
    if (!page.messages.length) break;
    messages.push(...page.messages);
    after = page.messages.at(-1).id;
  }
  assert.equal(messages.length, 70);
  assert.deepEqual(messages.map(x => x.id), [...messages.map(x => x.id)].sort());
  const topic = r.topics.values().next().value;
  const restarted = new ReplyTopic({ storage: topic.storage });
  const late = await (await restarted.fetch(new Request(r.url, { method: 'POST', body: 'after restart' }))).json();
  assert.ok(late.id > after);
  assert.deepEqual((await (await r.send(r.url.replace(/a{32}/, 'b'.repeat(32)))).json()).messages, []);
});

test('request limits, malformed routes and cursors, and retention cleanup', async () => {
  const r = relay();
  assert.equal((await r.send('https://relay.example/other')).status, 404);
  assert.equal((await r.send(r.url + '?after=a/b')).status, 400);
  assert.equal((await r.send(r.url, { method: 'PUT' })).status, 405);
  assert.equal((await r.send(r.url, { method: 'POST', body: 'é'.repeat(32769) })).status, 413);
  assert.equal((await r.send(r.url, { method: 'POST', body: 'é'.repeat(32768) })).status, 200);
  const topic = r.topics.values().next().value;
  assert.ok(await topic.storage.getAlarm() > Date.now());
  topic.sql.exec('UPDATE replies SET at = 0');
  assert.deepEqual((await (await r.send()).json()).messages, []);
  await topic.alarm();
  assert.equal(topic.sql.exec('SELECT COUNT(*) AS n FROM replies').one().n, 0);
});
