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
  there's nothing to read its result with.
- **Trek's remote endpoint** (Tailscale) is reachable only from the user's own devices, not from
  Grok Bot's servers, and would open a door into Trek for a cloud service.
- **A relay the user picks** is what Trek does: a topic on an [ntfy](https://ntfy.sh) server
  (ntfy.sh, or their own) or the small Cloudflare Worker in
  [`bot-replies/relay-worker.js`](bot-replies/relay-worker.js), run in their own account. The bot
  posts its answer to the topic; Trek reads the topic, the way ntfy's own app does
  (`GET <topic>/json?poll=1&since=<id>`). Nothing listens on the user's computer.

What holds:

- **Nothing of Trek's in the path.** The event goes from Trek to Grok Bot; the answer from Grok
  Bot to the user's relay and from there to Trek.
- **Secrets stay in the keychain.** The topic (`trek-` and 32 random hex) and the bot's reply
  token (64 random hex) are made when replies are turned on and saved in the keychain under
  `bot-reply:<bot id>`, never in `bots.json`. They're registered with the session scrubber, so
  they're cut out of logs, transcripts and anything else that leaves Trek, and a `Route` prints
  only its relay's host.
- **The relay can't forge an answer.** It sees the answers that pass through it (ntfy.sh is
  public, so pick your own server or Worker to keep them private), but never the token: that goes
  only to the bot, inside the event, over HTTPS. Trek takes an answer only when it's signed with
  the bot's token (HMAC-SHA256) and answers an event Trek sent that bot within the last week. Anything else on the topic is set aside, and the bot's Activity says how much.
- **The event carries only what the user sent**, plus the minimum to answer: no name, path,
  thread or anything of another conversation.
- **An answer is untrusted text.** It's shown as plain text (control and bidi marks removed, at
  most 32,000 characters), never run, and starts no tool or agent.
- **Turning replies off** deletes the topic and token, so an answer signed with the old token is
  never taken again; removing the bot does the same.
- **The relay is https** (or http to this computer only), with no login, query or fragment in
  its address.

## Turning it on

In **Bots**, open the Grok Bot routine's settings. Under **Replies**, keep `https://ntfy.sh` or
give your own relay's address, and click **Turn on replies**. Then copy the instructions shown
there (**Copy**) into the routine's instruction: in Grok Bot, ask it to edit the routine. They
hold no secret; the address and token come with each run.

After a run, Trek reads the relay each tick (20 s) while the answer is awaited (an hour, shown as
Working), then every two minutes for a day for a late one. It never reads it when nothing has
been run.

### Your own relay on Cloudflare

1. Create a KV namespace and a Worker with [`bot-replies/relay-worker.js`](bot-replies/relay-worker.js).
2. Bind the namespace to the Worker as `REPLIES`, and deploy.
3. Give Trek the Worker's address (`https://<name>.<account>.workers.dev`) as the relay.

It keeps answers seven days, answers only on `trek-` topics, and knows no token.

## The event (Trek → bot), `trek.bot-event/1`

Trek POSTs this JSON to the routine's webhook, with the routine's bearer key:

```json
{
  "schema": "trek.bot-event/1",
  "source": "Trek",
  "kind": "note",
  "event_id": "evt_6f1c0e5a9b2d4c7e8f0a1b2c3d4e5f60",
  "note": "What the user wrote",
  "reply_url": "https://ntfy.sh/trek-<32 hex>",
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

The iPhone and iPad list and manage the computer's bots (Bots), where a routine whose answer is
awaited shows Working, as on the computer. They have no bot chat, so the answer itself is read in
the computer's Bots. Trek's alert when an answer comes ("Lead answered") names the bot, never
what it said.
