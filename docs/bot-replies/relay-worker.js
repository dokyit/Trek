// A reply relay for Trek's bots, to run in your own Cloudflare account (docs/bot-replies.md).
//
// It speaks the part of ntfy's protocol Trek uses, so Trek reads it as it reads ntfy:
//   POST /<topic>                         a bot posts its signed answer (the body, as it is)
//   GET  /<topic>/json?poll=1&since=<id>  Trek reads what came after <id> ("all": everything)
// A topic is `trek-` and 32 hex characters, made by Trek for each bot. Messages are kept 7 days.
//
// Setup: create a KV namespace, bind it to this Worker as REPLIES, deploy, and give Trek the
// Worker's https address as the bot's relay. Nothing here knows a reply token: Trek checks each
// answer's signature itself, so this relay can't forge one either.

const TOPIC = /^trek-[0-9a-f]{32}$/;
const MAX_BODY = 64 * 1024;
const KEEP_SECONDS = 7 * 24 * 3600;

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const parts = url.pathname.split("/").filter(Boolean);
    const topic = parts[0];
    if (!topic || !TOPIC.test(topic)) {
      return new Response("not found\n", { status: 404 });
    }
    if (request.method === "POST" && parts.length === 1) {
      const body = await request.text();
      if (new TextEncoder().encode(body).length > MAX_BODY) {
        return new Response("too large\n", { status: 413 });
      }
      const time = Math.floor(Date.now() / 1000);
      // Ordered by time (fixed width), then random: `since` compares them as text.
      const id =
        Date.now().toString(36).padStart(10, "0") +
        crypto.randomUUID().replace(/-/g, "").slice(0, 8);
      await env.REPLIES.put(`${topic}/${id}`, body, {
        expirationTtl: KEEP_SECONDS,
        metadata: { time },
      });
      return Response.json({ id, time, event: "message", topic });
    }
    if (request.method === "GET" && parts.length === 2 && parts[1] === "json") {
      const since = url.searchParams.get("since") || "all";
      const lines = [];
      let cursor;
      do {
        const page = await env.REPLIES.list({ prefix: `${topic}/`, cursor });
        for (const key of page.keys) {
          const id = key.name.slice(topic.length + 1);
          if (since !== "all" && id <= since) continue;
          const message = await env.REPLIES.get(key.name);
          if (message === null) continue;
          const time = (key.metadata && key.metadata.time) || 0;
          lines.push(JSON.stringify({ id, time, event: "message", topic, message }));
        }
        cursor = page.list_complete ? undefined : page.cursor;
      } while (cursor);
      return new Response(lines.map((l) => l + "\n").join(""), {
        headers: { "content-type": "application/x-ndjson" },
      });
    }
    return new Response("not found\n", { status: 404 });
  },
};
