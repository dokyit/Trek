# Bot replies: two-way Grok Bot routines

A Grok Bot routine is started by its webhook, and Grok Bot has no API to read a run's answer.
So a routine's answer used to stay in Grok Bot: Trek said "Run started 01:40. Its answer is in
Grok Bot." and that was all. With **replies on**, each run tells the routine where to answer, and
the answer shows in the bot's chat in Trek.

Code: `crates/trek-core/src/bots/reply.rs` (schemas, signing, reading the relay),
`crates/trek-core/src/bots/grok_bot.rs` (the event), `crates/trek-app/src/workspace/bots.rs`
(turning replies on and off, reading the relay, taking answers). Tests:
`crates/trek-core/src/bots/reply.rs`, `crates/trek-app/tests/bot_replies.rs`.

## The design, and the privacy it keeps

Trek runs no server of its own and collects nothing, so the answer can't come to a Trek service.
Of the ways back:

- **The bot service's own API** would be simplest, but Grok Bot's webhook only starts a run;
  there's nothing to read its result with. (A platform that has one, as Manus does, is read
  through it, with no relay.)
- **Trek's remote endpoint** (Tailscale) is reachable only from the user's own devices, not from
  Grok Bot's servers; making it public (Funnel) would open a door into Trek for a cloud service.
- **The user's iCloud** (as phone notifications use) can't be written by a bot: CloudKit's private
  database takes only the user's own signed-in devices.
- **A relay of the user's own** is what Trek does: the small Cloudflare Worker in
  [`bot-replies/relay-worker.js`](bot-replies/relay-worker.js), run in their own account (or any
  server of theirs that speaks the same protocol, below). The bot posts its answer to a topic
  there; Trek reads the topic. Nothing listens on the user's computer, and there's no default
  relay: Trek offers none of anyone else's.

What holds:

- **Nothing of Trek's in the path.** The event goes from Trek to Grok Bot; the answer from Grok
  Bot to the user's relay and from there to Trek.
- **Secrets stay in the keychain.** The topic (`trek-` and 32 random hex) and the bot's reply
  token (64 random hex) are made when replies are turned on and saved in the keychain under
  `bot-reply:<bot id>`, never in `bots.json`. They're registered with the session scrubber, so
  they're cut out of logs, transcripts and anything else that leaves Trek, and a `Route` prints
  only its relay's host.
- **The relay can't forge an answer.** It's the user's own and keeps the answers for Trek to
  read, but it never sees the token: that goes only to the bot, inside the event, over HTTPS. Trek takes an answer only when it's signed with
  the bot's token (HMAC-SHA256) and answers an event Trek sent that bot within the last week. Anything else on the topic is set aside, and the bot's Activity says how much.
- **The event carries only what the user sent**, plus the minimum to answer: no name, path,
  thread or anything of another conversation.
- **An answer is untrusted text.** It's shown as plain text (control and bidi marks removed, at
  most 32,000 characters), never run, and starts no tool or agent.
- **Turning replies off** deletes the topic and token, so an answer signed with the old token is
  never taken again; removing the bot does the same.
- **The relay is https** (or http to this computer only), a plain host name (the field's `<you>` hint
  left in is refused), with no login, query or fragment in
  its address.

## Turning it on

Set up your relay first (below). Then in **Bots**, open the Grok Bot routine's settings. Under
**Replies**, give your relay's address, and click **Turn on replies**. Then copy the instructions shown
there (**Copy**) into the routine's instruction: in Grok Bot, ask it to edit the routine. They
hold no secret; the address and token come with each run.

After a run, Trek reads the relay each tick (20 s) while the answer is awaited (an hour, shown as
Working), then every two minutes for a day for a late one. It never reads it when nothing has
been run.

### Your own relay on Cloudflare

1. Copy the `docs/bot-replies/` folder and choose a Worker name in `wrangler.jsonc`.
2. In your own Cloudflare account, deploy with `npx wrangler deploy` from that folder. The config creates a SQLite-backed Durable Object binding named `REPLIES`; no KV namespace is needed.
3. Give Trek the Worker's address (`https://<name>.<account>.workers.dev`) as the relay.

It keeps answers seven days, answers only on `trek-` topics, and knows no token. Its topic is a secret read/write address: anyone who learns it can read answers. The relay
operator (your Cloudflare account) can read them too. Keep Worker request logging off (the
supplied config disables observability). This is not end-to-end encryption.

A Durable Object serializes each topic's writes with persistent sequence numbers; advancing a
cursor cannot skip a concurrent or same-millisecond reply. KV's eventual consistency is unsuitable
for that guarantee. Replies expire after seven days and an alarm deletes them; Cloudflare's own
storage recovery policy may retain recoverable history. No Worker is deployed by Trek.

Run the relay's local protocol tests with `node --test docs/bot-replies/relay-worker.test.mjs`
(Node 22.16+ with `node:sqlite`).

### The relay protocol, `trek.bot-relay/1`

What any relay of the user's must do, so Trek can read it:

- `POST <relay>/<topic>`: keep the body as it is (up to 64 KB), and answer `{"id": "<id>"}`.
  Ids are letters and digits (at most 64) and strictly increase as writes commit. Reads must be strongly consistent; a later id must never become visible before an earlier committed body. The supplied Worker uses padded sequence numbers.
- `GET <relay>/<topic>?after=<id>` (no `after`: everything kept): answer
  `{"schema": "trek.bot-relay/1", "messages": [{"id": "…", "time": <seconds>, "body": "…"}]}`,
  oldest first, in bounded pages (the Worker returns at most 32). Trek reads nothing from an address that doesn't answer with that schema, and
  says so.

## The event (Trek → bot), `trek.bot-event/1`

Trek POSTs this JSON to the routine's webhook, with the routine's bearer key:

```json
{
  "schema": "trek.bot-event/1",
  "source": "Trek",
  "kind": "note",
  "event_id": "evt_6f1c0e5a9b2d4c7e8f0a1b2c3d4e5f60",
  "note": "What the user wrote",
  "reply_url": "https://trek-replies.<you>.workers.dev/trek-<32 hex>",
  "reply_token": "<64 hex>",
  "reply_schema": "trek.bot-reply/1",
  "reply_how": "To answer in Trek, POST JSON …"
}
```

| Field | |
|---|---|
| `schema` | This format's name and version. |
| `source` | Always `Trek`. |
| `kind` | `note` (the user wrote to the bot) or `run-now` (the user pressed Run now). |
| `event_id` | `evt_` and 32 random hex, new for each run. |
| `note` | What the user wrote; `Run now, from Trek` for Run now. |
| `reply_url`, `reply_token`, `reply_schema`, `reply_how` | Only with replies on. Where and how to answer. |

With replies off the event has no `reply_*` fields, as before.

## The reply (bot → relay → Trek), `trek.bot-reply/1`

One HTTP POST to `reply_url`, with this JSON as the body:

```json
{
  "schema": "trek.bot-reply/1",
  "event_id": "evt_6f1c0e5a9b2d4c7e8f0a1b2c3d4e5f60",
  "text": "The answer, as plain text",
  "signature": "<lowercase hex HMAC-SHA256 of event_id + \"\\n\" + text, keyed with reply_token>"
}
```

In Python:

```python
import hmac, hashlib, json, urllib.request
sig = hmac.new(reply_token.encode(), (event_id + "\n" + text).encode(), hashlib.sha256).hexdigest()
body = json.dumps({"schema": "trek.bot-reply/1", "event_id": event_id, "text": text, "signature": sig}).encode()
urllib.request.urlopen(urllib.request.Request(reply_url, data=body, method="POST"))
```

The bot should never put `reply_token` in its answer, a file, a message, or anywhere but that
signature, and post only to the `reply_url` of the event it's answering. A run may answer more
than once; each answer shows in order.

## The instructions to paste into the routine

The same text as the settings sheet's **Copy** (`reply::instructions()`):

```text
Answering in Trek (two-way runs)

Trek starts this routine with a JSON body like:
{"schema":"trek.bot-event/1","source":"Trek","kind":"note","event_id":"evt_…","note":"what the user wrote","reply_url":"https://…","reply_token":"…","reply_schema":"trek.bot-reply/1"}

Do what the note asks. Then, when the body has a reply_url, finish the run by sending your answer back to Trek: one HTTP POST to reply_url with this JSON body:
{"schema":"trek.bot-reply/1","event_id":"<event_id from the body>","text":"<your answer, plain text>","signature":"<signature>"}

signature is the lowercase hex HMAC-SHA256 of event_id, a newline, then text, keyed with reply_token. In Python:

import hmac, hashlib, json, urllib.request
sig = hmac.new(reply_token.encode(), (event_id + "\n" + text).encode(), hashlib.sha256).hexdigest()
body = json.dumps({"schema": "trek.bot-reply/1", "event_id": event_id, "text": text, "signature": sig}).encode()
urllib.request.urlopen(urllib.request.Request(reply_url, data=body, method="POST"))

Rules: never put reply_token in your answer, a file, a message or anywhere but that signature. Post only to the reply_url of the event you're answering. Trek shows your answer as plain text; it runs nothing from it.
```

## iPhone and iPad

The iPhone and iPad list and manage the computer's bots. A routine awaiting an answer shows
Working, as on the computer; its details show **Latest answer**, refreshed while the page is open.
That answer travels only over the existing paired connection, after the computer verified and
redacted it, and is rendered verbatim without links or Markdown. The full chat and reply setup
remain on the computer. Trek's alert ("Lead answered") names the bot, never what it said.
