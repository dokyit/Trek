// Run in your own Cloudflare account; see ../bot-replies.md and wrangler.jsonc.
// Topic URLs are bearer capabilities: keep them private. No reply token reaches this relay.
const SCHEMA = "trek.bot-relay/1";
const TOPIC = /^\/trek-[0-9a-f]{32}$/;
const ID = /^[0-9]{16}$/;
const MAX_BODY = 64 * 1024;
const KEEP_MS = 7 * 24 * 3600 * 1000;

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (!TOPIC.test(url.pathname)) return new Response("not found\n", { status: 404 });
    return env.REPLIES.get(env.REPLIES.idFromName(url.pathname)).fetch(request);
  },
};

// One strongly consistent, ordered mailbox per topic. Sequence numbers, rather than clocks or
// random suffixes, ensure same-millisecond/concurrent posts cannot be skipped by an `after` read.
export class ReplyTopic {
  constructor(ctx) {
    this.storage = ctx.storage;
    this.sql = ctx.storage.sql;
    this.sql.exec("CREATE TABLE IF NOT EXISTS replies (seq INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, body TEXT NOT NULL)");
  }

  async fetch(request) {
    const url = new URL(request.url);
    if (request.method === "POST") {
      const reader = request.body?.getReader();
      const chunks = [];
      let size = 0;
      if (reader) {
        for (;;) {
          const { done, value } = await reader.read();
          if (done) break;
          size += value.byteLength;
          if (size > MAX_BODY) {
            await reader.cancel();
            return new Response("too large\n", { status: 413 });
          }
          chunks.push(value);
        }
      }
      const bytes = new Uint8Array(size);
      let offset = 0;
      for (const chunk of chunks) { bytes.set(chunk, offset); offset += chunk.byteLength; }
      const body = new TextDecoder().decode(bytes);
      const at = Date.now();
      // Schedule cleanup before writing; an existing earlier alarm is left alone.
      if (await this.storage.getAlarm() === null) await this.storage.setAlarm(at + KEEP_MS);
      const row = this.sql.exec("INSERT INTO replies (at, body) VALUES (?, ?) RETURNING seq", at, body).one();
      return Response.json({ id: String(row.seq).padStart(16, "0") }, { headers: { "cache-control": "no-store" } });
    }
    if (request.method === "GET") {
      const after = url.searchParams.get("after") || "";
      if (after && !ID.test(after)) return new Response("bad after\n", { status: 400 });
      const rows = this.sql.exec("SELECT seq, at, body FROM replies WHERE seq > ? AND at > ? ORDER BY seq LIMIT 32", Number(after || 0), Date.now() - KEEP_MS).toArray();
      const messages = rows.map(row => ({ id: String(row.seq).padStart(16, "0"), time: Math.floor(row.at / 1000), body: row.body }));
      return Response.json({ schema: SCHEMA, messages }, { headers: { "cache-control": "no-store" } });
    }
    return new Response("not allowed\n", { status: 405 });
  }

  async alarm() {
    this.sql.exec("DELETE FROM replies WHERE at <= ?", Date.now() - KEEP_MS);
    const next = this.sql.exec("SELECT MIN(at) AS at FROM replies").one().at;
    if (next !== null) await this.storage.setAlarm(next + KEEP_MS);
  }
}
