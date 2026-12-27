# Secrets

How an agent uses a password, key or token without being handed it. The code is
`trek_core::secrets` and `crates/trek-app/src/workspace/secret_use.rs`; the settings are
Settings › Passwords & Keys.

A connection's sign-ins (an MCP server's OAuth sign-in and its header and environment tokens) are
kept in the system's secret store with Trek's other secrets (`trek_core::keychain`).

## References

An agent names where a secret lives, never the secret itself. Trek fetches the value only after
the user says yes, uses it, and drops it.

| Reference | Where the value is |
| --- | --- |
| `keychain://NAME` | Saved in Trek (Passwords & Keys › Saved in Trek), in the system's secret store |
| `op://vault/item/[section/]field` | 1Password, through its `op` CLI (1Password's own syntax) |
| `bw://<item>/<field>` | Bitwarden Password Manager, through `bw` |
| `bws://<secret id>` | Bitwarden Secrets Manager, through `bws` |
| `doppler://<project>/<config>/<NAME>` | Doppler |
| `infisical://<project id>/<env>/[<folder>/]<NAME>` | Infisical |
| `vault://<site>[/<user name>]` | A password saved in Trek's Browser, for filling a page only |

- `trek_core::secrets::reference` has the syntax and the checks: no part that a provider's CLI
  would read as an option of its own.
- `bws`, `doppler` and `infisical` are downloaded by Trek itself, pinned to one version and checked
  against their makers' checksums (`secrets::tools`); one on the `PATH` is never used.
- A reference may appear in the transcript and the audit log. It never goes in a usage event:
  vault and item names can say something.

On Linux the system's secret store is the desktop's keyring (GNOME Keyring, KWallet). It keeps passwords
and keys safe while it's locked; once it's unlocked, other programs you run can read what's in it.

## How an agent uses one

Trek's own tools. The first three are offered in every session:

- **`list_secrets`**: the password managers connected and the shape of their references, the
  `keychain://` names, the references granted or used before in this project (or for this bot),
  and the names a secrets service lists. Never a value.
- **`run_with_secrets`**, the one agents are steered to: Trek runs the agent's command itself, in
  the thread's folder, with each value in that process's environment alone. What the command
  prints comes back with the values taken out, and its exit code.
- **`use_secret`**: a private file (0600) whose path the agent gets, deleted when the turn ends.
- **`browser_fill_secret`** (Trek's Browser, on a Mac and Linux): Trek fills a field of the page itself.
  The value goes into the page and nowhere else. On Linux every fill asks, whatever was granted,
  and none is made while the keyring is locked: an agent never has the desktop ask for it.

No tool hands a value back to the agent.

`request_secret` is the other way in: the agent asks the user to type a value on a card, and gets
the path of a private file that holds it. Those files last until Trek quits.

## The card

Each use puts a card on the thread, and on a paired phone, unless a grant covers it: the
reference, what happens to it (the whole command, the page and field, or "a file for this turn")
and the agent's reason. It's asked at every access level, Full access included: it's about where a
secret goes, not how the agent works.

- **Deny** and **Allow once**.
- **Allow in this project…**: for an hour, until Trek quits, or always (one exact reference only).
- **Allow for this bot…**, in a bot's thread: the same lengths, for that bot alone.

A command Trek runs still meets the user's deny rules. A project's grant answers only where the
thread's level wouldn't have asked about the command anyway, and only for the hosts it names; a
bot's may be for the one command its card showed. Where someone
else's words began the work (a chat app, a group, the bot staff, Muse, a plugin), every use asks
and no grant answers (`Workspace::secret_each_time`). A secret's card is answered on the computer
or a paired device, never from a bot's chat.

## Grants

A grant is the user's yes ahead of time (`secrets::grants`).

- One for an hour or until Trek quits lives in Trek's memory alone.
- An "always" grant is kept in Trek's settings with a seal beside it: an HMAC-SHA256 under a key
  this install keeps in the system's secret store. A grant an agent writes into the settings file
  counts for nothing.
- Grants never live in a project's folder, which is the agent's to write. Threads in a project and
  its worktrees share its grants; a thread with no project has none.
- A bot's grants are for that bot alone, in whatever project it works. Removing the bot removes
  them.
- Passwords & Keys › Activity lists every grant, each with **Revoke**.

## The audit log

`<data>/audit/connections.jsonl` (`secrets::audit`) has one JSON line for each request, answer
and outcome: when, the thread, project, agent and computer, the references, the mode, the command
as the card showed it, and who decided (this computer, a paired device by name, or a grant). Never
a value. It's private (0600 in a 0700 folder) and never sent anywhere.

- Each line carries the SHA-256 of the line before it, and the newest line's hash is kept in the
  system's secret store. An edited line, lines cut off the end or a changed last line no longer
  match. Trek then writes a line saying the log was changed, so it reads as changed from then on.
- Lines older than a year are dropped from the front; the chain holds from the first line kept.
- Passwords & Keys › Activity shows it, and exports it as CSV.

## Scrubbing

Every value Trek fetches is registered for scrubbing (`secrets::remember_value`) in the forms a
command is likely to print it in: as it is, base64 (standard and URL-safe, alone or inside a larger
blob), hex, percent-encoded, JSON-escaped and shell-quoted (`secrets::encodings`). A value typed on
a `request_secret` card is registered as it was typed (`session_secrets::remember`). Trek takes
them out of:

- what `run_with_secrets` returns, before the agent sees it;
- every tool result of Trek's own agent (Direct), before it goes to the model;
- transcripts, log lines, crash reports, and whatever a paired device is sent.

Besides values it knows, `scrub::redact_secrets` takes out text shaped like a secret (provider
keys, `Bearer …`, `password: …`, PEM blocks) from logs and shared transcripts.
