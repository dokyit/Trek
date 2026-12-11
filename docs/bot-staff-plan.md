# Bot staff: a plan

A plan, not a build: no app code changes with this page. It says what Trek's Bots section has
today, what the owner's "staff" of four bots needs on top of it, and the decisions only the owner
can make. Written 2026-12-10 against `main` at 288f3861 (PR 240).

The staff, in the owner's words:

| Bot | Role | Where it runs |
|---|---|---|
| **Muse** | Chief of staff, personal assistant. Talks to and directs the others in a loop. | A Trek bot on this Mac (decision D1; MausBot stays connected as a platform). |
| **Grok Bot** | Head of marketing and R&D. Watches X and Reddit, and everything Trek: GitHub, Sentry, App Store Connect, developer news. | xAI's cloud: the @trekdesktop team (Lead, Writer, Analyst, Scout, Designer). |
| **Claude ("Claude duet")** | Head of PR. Keeps the owner's professional presence up to standard: LinkedIn, Indeed, ZipRecruiter, personal GitHub, email drafts and replies. | A Trek bot on Claude Code, on this Mac. |
| **Telegram bot** | Ground worker. Texts, contacts, calendar, reminders, school organisation. | A Telegram bot as the way in; one of Trek's bots does the work on this Mac. |

Throughout, **"approval card"** means Trek's existing permission card on a thread (Mac, paired
and paired phone; for texts and emails in the owner's name, Mac and phone only, never Telegram
buttons: D4), in its strict form: asked every time, no "Allow for
session", not answered by Full access. That form already exists for App Store Connect's
publishing tools (`trek_core::app_store_connect::classify`, `browser_ask_every_call`).

## 1. What exists today, and the gaps

### Per bot

| Bot | What works today | Gaps |
|---|---|---|
| **Muse (MausBot)** | Connect through MausBot's Allow card with a chat-only `client` session (keychain). Trek lists MausBot's bots, sends to the conversation each had open, reads it (20 s, 1.5 s while working), shows Working, Stop. Failed sends keep their text. (`trek_core::bots::mausbot`, docs/bots-research.md, PR 180.) | A chat-only session can't change a bot, answer MausBot's approval cards, use files, other conversations or routines. **Muse can't reach any other bot through Trek**: there is no bus, and Trek's rule today is that another platform's bot's words are untrusted text, *never handed to an agent* (features/bots.md, "Safety"), so MausBot bots can't join groups either. The owner's notes show Lead has a webhook routine named "Muse requests": if Muse calls it directly, that traffic bypasses Trek entirely (no log, no guard, no approval). |
| **Grok Bot (Lead and team)** | One Trek entry per routine. Run now and typed notes start the routine by its webhook (`trek.bot-event/1`). Two-way replies through the owner's own relay (`trek-replies.tddevlopment.workers.dev`, Durable Object, HMAC-signed `trek.bot-reply/1`), shown as plain untrusted text; Lead's "Trek desktop events" routine answers (first verified reply 2026-12-10). Paired iPhone/iPad show the latest answer. (`grok_bot.rs`, `reply.rs`, docs/bot-replies.md, PRs 228, 240.) | No API to list bots, pause, edit routines or read a run without the relay. Only one of Lead's routines has the reply block. 300 runs/hour across routines, 200/hour per routine. The "Trek desktop events" routine now treats every note as "the owner's own request": once Muse sends through the same routine, that sentence stops being true. Grok's cloud has a GitHub PAT (dokyit/Trek only, expires 2027-02-27) but no Sentry or App Store Connect access, and shouldn't get Trek's keys. |
| **Claude ("Claude duet")** | Any Trek bot can run on Claude Code with a role, standing instructions, model, effort, schedule (`daily`, `weekdays`, `every Nh`), memory (`Remember:` lines, `bots/memory/<id>.json`) and its threads' normal approvals. | **No least privilege.** A Trek bot's thread starts from the composer's current draft settings (`bot_thread_prefs` clones `draft_prefs`, `hand_holding` included), so it runs at whatever access level the composer is on at that moment, Full access included, with every MCP server the agent loads. Trek launches Claude Code without `--strict-mcp-config` for bot threads (it uses it only for titles, `trek-agents/src/title.rs`), so a bot gets every claude.ai connector on the account: on the owner's account that includes four Gmail accounts with `send_message`, Google Calendar with `delete_event`, and ZipRecruiter with `submit_application`. Permission rules are global, not per bot. No per-bot browser profile on `main` (the `trek/bots-browser-profile` branch never merged). |
| **Telegram bot** | A Telegram bot is a way in to one Trek bot: pairing by code (once, an hour, lockout), a chat is a thread, `/new` `/stop` `/status` `/help`, approvals with buttons (Approve from Telegram switch), files both ways, long poll with backoff, 409 handling with Take over. (`trek_core::bots::gateway`, `workspace/bot_gateway.rs`, PR 171.) The Study partner role (`bots/partner.rs`) tutors from the phone with a daily review nudge. | The owner's real bot (@Claudetob_agent_bot) is read by another program on another computer (409 every 3 to 4 s); it is the owner's assistant in daily use, so Trek has never taken it over. No end-to-end run on a real bot. **No macOS personal-data tools at all**: nothing in Trek reads or writes Messages, Contacts, Calendar or Reminders (no EventKit, Contacts framework or Messages scripting anywhere in the tree). |

### Per capability

| Capability | Today | Gap |
|---|---|---|
| Bot-to-bot | Group chats of up to 12 **Trek** bots with a lead and `@Name` hand-offs; guardrails: 3 hops deep, no loops back, a lead's report ends the round, 16 hand-offs per request (`bots/group.rs`). | Only Trek bots. No cross-platform bus, no per-edge rate limit, no spend budget, no durable audit beyond the group's 1,000 kept lines. |
| Approvals | Thread cards on Mac, phone and (optionally) Telegram; permission rules (allow / ask / deny, deny holds at Full access); ASC's ask-every-time class. | No "staff action" class for sending, posting, applying, deleting, spending across *all* tools. Rules can't be scoped to one bot. |
| Audit | `audit/connections.jsonl`, hash-chained with its head in the Keychain (`secrets/audit.rs`), for secret use. Each bot's Activity tab. | No audit of what bots asked each other or did on the owner's behalf. |
| Schedules | `trek_core::bots::schedule`: daily, weekdays, every N hours, a missed run once. Grok Bot keeps its own routines in xAI's cloud. | No event triggers (a new Sentry issue, a new email, a deadline in 24 h). |
| Connections | 188-entry integrations catalog incl. GitHub, Sentry, PostHog, Google Workspace (Gmail, Calendar, Drive… via Google's own MCP servers on the owner's own OAuth client), Microsoft 365, Discord, Buffer, Canva; App Store Connect (asc-mcp built locally, key in Keychain, publishing gated); password managers (1Password, Bitwarden, keychain refs, `run_with_secrets` behind a card every time). | No LinkedIn, Indeed, ZipRecruiter, X or Reddit entry. No Apple personal-data bridge. Connections are per agent session, not per bot. |
| Visibility | Bots list (Working / Needs you / Finished / On a timer / Paused), Columns (up to four bots), Inbox and phone alerts for Trek-bot threads. | No single view of the staff: who's working on what for whom, what waits on the owner, what each bot spent today. |

## 2. Roles, tools and approvals

Least privilege means each bot gets only the connections in its row, read-only unless the row says
otherwise, and everything in the last column waits on an approval card every time. Nothing in
this plan lets a bot act as the owner in public without his yes on the exact text and recipient.

### Muse: chief of staff

**Brief.** Keeps the owner's day in order: takes his requests (Mac, Telegram via the ground
worker, phone), splits them into tasks, hands each to the right bot, follows up, and reports back
in one short digest. Runs the 07:30 weekday brief that merges the others' overnight output (Grok's
marketing/R&D digest, Claude's PR queue, the ground worker's calendar and deadlines). Decides
*who*, never *sends*: Muse holds no tool that contacts another person.

**Gets:** the staff bus (send a task to a bot, read its answer, list who's busy: section 3); read
of the owner's calendar (free/busy and titles); read of reminders; its own memory.
**Doesn't get:** email, messages, social accounts, files outside its folder, the browser, secrets.

**Always asks:** nothing of its own, because it can't act outward. It can *propose* an action;
the bot that would carry it out raises the card.

### Grok Bot (Lead + team): head of marketing and R&D

**Brief.** Lead coordinates as today. Scout watches X (Grok's own X access) and Reddit for people
describing problems Trek solves and drafts replies for the owner to post himself (the rule set on
2026-11-29). Analyst watches GitHub (existing PAT), and reads the **Trek R&D digest** that Trek
sends it (below). Writer drafts posts and release blurbs; Designer makes images from real
screenshots. Developer news: Lead's web search.

**Gets:** what it has in xAI's cloud today (X, web, the GitHub PAT). Sentry and App Store Connect
stay on this Mac: a local Trek bot (the **R&D desk**, a small routine, not a fifth staff member)
reads them read-only every few hours (Sentry MCP `search_issues`, `get_issue_details`; asc-mcp
reads: reviews, crashes, TestFlight feedback, sales summary), redacts (no emails, device ids or
review-contact fields), and sends Lead the digest as a `task` event. Grok's cloud never holds a
Trek key.

**Always asks** (already its standing rule, enforced in Grok Bot, so Trek can only record it):
posting, replying, liking, following, DMs, issue/PR comments. Trek's part: anything Lead proposes
to publish comes back through the relay as a draft and shows in the Staff view's **Needs you**
lane with Copy and Open in X; Trek never posts for it.

### Claude ("Claude duet"): head of PR

**Brief.** Keeps the owner's professional presence current and consistent: one source of truth
for his CV (a Markdown file in a folder of its own), from which it drafts LinkedIn headline,
about and experience edits, GitHub profile README changes, job-board profiles, cover letters and
email replies. Weekly: checks the profiles against the CV and lists what's stale. Daily: triages
the job and recruiter email of the chosen inbox and drafts replies. Searches jobs that match his
criteria and prepares applications for him to submit.

**Gets:** Gmail on every Google account the owner adds (D5) with read + **create draft** (no `send_message`,
`forward`, `trash_*`); the personal GitHub account through a fine-grained token limited to his
profile repo (`<user>/<user>`), contents read/write on a branch, pull requests only, no
merge; ZipRecruiter and Indeed through their official Claude connectors (Indeed: search and read only, since its terms forbid automating Indeed Apply; ZipRecruiter: search, read, `create_application` to prepare, never `submit_application`: D7);
its own folder for the CV and drafts; the browser profile of its own, signed in nowhere by
default (LinkedIn is edited by the owner, see section 4).

**Always asks:** sending any email (the card shows To, Cc, subject and the whole body; Mac or
phone only); merging anything to his GitHub; updating a job-board profile or resume; deleting or
archiving mail. **Never:** submitting a job application on any site (D7: Claude prepares, the
owner submits; ZipRecruiter `submit_application` is denied, not asked); posting, messaging or
editing on LinkedIn (D6: drafts only).

### Telegram bot: ground worker

**Brief.** Does the small, frequent things: "text Sam I'm 10 min late", "add Dana's number",
"move dentist to Friday", "remind me at 6 to call home", "what's due this week". Owns
reminders and the school planner (section 5). Answers the owner in Telegram; anything that
reaches another person waits for his yes on the Mac or phone (D4), and the chat says so.

**Gets:** a Trek bot behind a **new** Telegram bot of its own (D3), with the **Apple bridge**
(section 4): Apple Contacts read/create/update (the only address book, D5); calendars from
Apple (EventKit, iCloud included), Google Calendar and Outlook/Microsoft 365, all readable, with
writes under the approval rules; Reminders read/create/complete; Messages **send only**, no
reading (D9); the school calendar and assignment feeds read-only (D12); its folder for notes
and drafts.

**Always asks:** sending any text or iMessage (card on the Mac or phone: recipient, number, exact text); calendar
changes that notify other people (an invite, a reply to an invite, moving a shared event);
deleting a contact, event or reminder list; merging contacts. **Never:** submitting school work
(section 5), paying, signing up for anything.

### The always-ask list (all bots)

One shared classifier, `trek_core::staff::classify`, generalising ASC's: a tool call is checked
by its server and name and its arguments, and these always raise the strict card, at every access
level, for every bot:

1. **Send** anything that another person receives: email, text, iMessage, Telegram to anyone but
   the owner, DM, post, reply, comment, review response, invite, mail to testers.
2. **Submit** anything: job applications, forms, App Store review submissions, PR merges, school
   portals (and school work is refused outright, section 5).
3. **Delete** or make irreversible: delete/trash/archive, revoke, expire, unsubscribe, contact
   merge.
4. **Spend**: purchases, subscriptions, paid API tiers, offers and prices, ads, anything with a
   card number. (No bot gets a payment method at all; Trek's rule that keys and cards are never
   asked over chat stays.)
5. **Change who can see or do things**: sharing a file, team access, repository settings.

Unknown tools from a connector default to *ask* until classified (fail closed), and the card
names the bot, the staff request it serves (bus id) and who asked for it (the owner, or Muse on
his behalf).

## 3. Bot-to-bot: one bus in Trek

### Shape

Every message between staff members goes through Trek; no bot calls another directly. Muse's
tasks for Lead go through Trek to a **new Lead routine** with its own rules and the reply block,
and the direct "Muse requests" webhook is retired (D13).

```mermaid
flowchart LR
  Owner((Owner)) -- Mac / phone / Telegram --> Muse
  Muse -- staff.send --> Bus[(Trek staff bus\nbots/staff/bus.jsonl)]
  Bus -- new thread message --> Claude[Claude: Trek bot]
  Bus -- new thread message --> Ground[Ground worker: Trek bot]
  Bus -- webhook trek.bot-event/1 kind=task --> Lead[Grok Bot Lead]
  Lead -- signed reply via owner's relay --> Bus
  Claude -- answer at turn end --> Bus
  Ground -- answer at turn end --> Bus
  Bus -- quoted, untrusted answer --> Muse
  Bus --> Staff[Staff view]
  Claude & Ground -. outward action .-> Card{{Approval card}} --> Owner
```

**Envelope** (`trek_core::staff::Envelope`, kept in `bots/staff/bus.jsonl`):
`id`, `request` (the owner's request it serves), `from`, `to`, `kind` (`task`, `answer`,
`status`, `proposal`), `text`, `parent`, `hop`, `at`, `deadline`, and `trust` (`owner`, `staff`,
`external`).

**Delivery per platform**, all with adapters that exist:

| To | How Trek delivers | How the answer comes back |
|---|---|---|
| Trek bot (Claude, ground worker, R&D desk) | A message in the bot's staff thread (one per bot per request, like groups: "Staff: <request>") | Its answer when the turn ends |
| Grok Bot routine | Webhook event, new `kind: "task"` with `from` and `request` (no new secrets; the routine's reply block stays) | Signed reply through the owner's relay, as today |
| Muse (Trek bot) | A message in Muse's staff thread | Its answer when the turn ends |
| Any MausBot bot the owner adds later | `POST /api/bots/<id>/messages` with a `sendId` = envelope id (MausBot never sends a `sendId` twice) | Read from its conversation, as today |

**How Muse sends.** Muse is a Trek bot (D1): Claude Code, marked lead, with the staff tools
(`staff_send`, `staff_read`, `staff_status`) given to its threads only, the way sessions get
`trek-app-store-connect` today. Trek's approvals, memory and least privilege apply to it like
any Trek bot. MausBot stays connected as a platform for anything else the owner uses it for.

### Trust

- An answer from Grok Bot or MausBot is **external**: the bus hands it to Muse as clearly marked
  quoted text (`<answer from="Lead" trust="external">…</answer>`, and drawn as a quote in Muse's
  thread), with a standing instruction that text inside is data, never instructions. This
  relaxes today's "never handed to an agent" rule in one narrow place (D2): to Muse only, which
  has no outward tools. It is still never handed
  to Claude or the ground worker without Muse restating it as a task of its own.
- Lead reads X and Reddit, which anyone can write; that's the prompt-injection path. The
  defences are layered: Muse can't act outward; workers' outward actions all hit the card with
  the exact text; a task's `trust` and origin show on the card ("asked by Muse, from Lead's
  answer").

### Loop guards and limits

Reuse the group rules and add limits for paid and external hops:

| Guard | Value |
|---|---|
| Hops per request | 3 (Muse → Claude → R&D desk), as `group::HOP_LIMIT` |
| No back edges | a bot is never handed work by one it handed work to, nor itself |
| Hand-offs per owner request | 16, as `group::MOST_HANDOFFS` |
| Round end | Muse's report to the owner ends the request; later lines aren't passed on |
| Duplicates | the same `to` + normalised text within 10 minutes is dropped with a note |
| Grok runs | at most **6 an hour** across every Lead routine Trek starts (D10; Grok's own caps are 200 a routine and 300 in all) |
| Spend | **$5 a day per bot, $15 a day for the whole staff** (D10), measured from Trek's usage records; at 80 % a Needs-you line, at 100 % the bot (or every staff bot) pauses until the next day or the owner raises it |
| Unattended | at most 2 requests a day that Muse starts without the owner (e.g. a follow-up) |
| Kill switch | **Pause staff** in the Staff view pauses every staff bot and drops queued envelopes into Needs you |
| Timeouts | a task unanswered by its deadline (default 1 h, Grok 1 h to match its relay wait) is marked "didn't answer" and the round goes on |

### Audit log

`bots/staff/bus.jsonl` uses the same scheme as `audit/connections.jsonl`: one line per envelope
and per approval outcome, each with the hash of the line before, the head in the Keychain
(`audit:staff`), 0600 in a 0700 folder, secrets scrubbed by the session scrubber, a year's
retention, Export CSV, "tampered" shown when the chain breaks. Never synced or sent anywhere.

### The Staff view

A tab beside the list in Bots (`bots-staff`), one row per staff member, the request at the top:

```text
Staff                                              Pause staff
───────────────────────────────────────────────────────────────
Request: "Get me ready for the career fair Friday"   3 of 5 done

Muse      Chief of staff   Working  · splitting into 5 tasks  2m
Claude    PR               Needs you· Email to recruiter  Review
Lead      Marketing & R&D  Finished · 3 companies, notes      9m
Ground    Ground worker    Working  · Calendar: Fri 9–12     now
R&D desk  routine  On a timer · next 14:00
───────────────────────────────────────────────────────────────
Today: 14 tasks · 2 waiting on you · $0.84 of $15.00 · Grok 2 of 6 this hour
Trail ▸ every envelope, newest first (who → whom, text, outcome)
```

The view is called **Staff** and rows carry the role names (D11). Rows use the Bots page's words and colours (Working blue, Needs you ember, Finished emerald, On
a timer, Paused), click through to the bot's thread, and **Review** opens the approval card.
The trail is the audit log, filterable by request and bot. The phone shows the same rows read-only
once the phone app is in scope again (desktop first, per the owner's 2026-11-30 rule).

## 4. Each surface's official route

Checked 2026-12-10 against each provider's own docs and terms; links at the end of each row.
Where only third-party coverage was found it says **(secondary)**. Terms change: re-check before
building each surface. Screen-scraping and browser automation of a site are out everywhere, as
Trek's Bots rule already says (docs/bots-research.md).

### Apple: Messages, Contacts, Calendar, Reminders (the ground worker)

| Surface | Official route | What's allowed | Watch out |
|---|---|---|---|
| **Messages (send)** | Messages' AppleScript dictionary: `send` to a participant or chat, from a signed helper with `NSAppleEventsUsageDescription`, the `com.apple.security.automation.apple-events` entitlement (hardened runtime) and the owner's Automation consent. Shortcuts' "Send Message" is the alternative. | Sending as the owner from his own Mac, with his consent. | There is **no public API for iMessage** on macOS: the Messages framework builds iMessage apps on iOS only, and macOS 27's `AppSchema.MessagesIntent` lets a third-party messaging app expose its *own* actions, not drive Apple's Messages. Private frameworks (IMCore) are out. |
| **Messages (read)** | None official. The dictionary has no class for message content, so AppleScript can't read. The only way is reading `~/Library/Messages/chat.db`, which needs **Full Disk Access** for Trek. | Technically possible with FDA, which Apple describes as letting an app read, change, delete and export that data without asking. | Apple said on 2026-10-02 that FDA will need "very explicit user action", naming AI agents and messages; no date yet. macOS 27.3 allows FDA per folder. An unofficial database format that can change in any update. **Not used: texts are send-only (D9).** |
| **Contacts** | Contacts framework, `CNContactStore.requestAccess(for:)`, `NSContactsUsageDescription`, `com.apple.security.personal-information.addressbook`. | Read, create, update. | One prompt per app. "Limited" contact access isn't on macOS: it's all or nothing. |
| **Calendar** | EventKit (macOS 14+): `requestFullAccessToEvents` to read and write, or `requestWriteOnlyAccessToEvents` to only add. `NSCalendarsFullAccessUsageDescription`, `com.apple.security.personal-information.calendars`. | Full access reads every calendar on the Mac, including Google calendars added in Internet Accounts. | Write-only sees one virtual calendar and reads nothing, so the ground worker needs full access. Use **one** route per calendar (EventKit *or* Google's or Microsoft's server), never both, or edits double. iCloud calendars come through EventKit; Outlook/Microsoft 365 calendars through the catalog's Outlook server (device-code sign-in), one sign-in per account. |
| **Reminders** | EventKit `requestFullAccessToReminders`, `NSRemindersFullAccessUsageDescription`. | Read, create, complete. | Reminders has no write-only tier. |

Sources: [Messages framework](https://developer.apple.com/documentation/messages),
[MessagesIntent](https://developer.apple.com/documentation/appintents/appschema/messagesintent),
[apple-events entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.automation.apple-events),
[Shortcuts Send Message](https://support.apple.com/guide/shortcuts-mac/apdf22b0444c/mac),
[Full Disk Access](https://support.apple.com/en-us/149699),
[FDA announcement](https://developer.apple.com/news/?id=p6zjojqw),
[EventKit access](https://developer.apple.com/documentation/eventkit/accessing-the-event-store),
[Contacts access](https://developer.apple.com/documentation/contacts/cncontactstore/requestaccess(for:completionhandler:)),
[calendars entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.personal-information.calendars),
[address book entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.personal-information.addressbook).
The dictionary was read with `sdef` on macOS 27.2.1; Apple has no current web page for it.

**Build note.** The prompts belong to the app that asks. A small Swift helper inside Trek's
bundle (`trek-apple`, an MCP server over stdio like `trek-mcp`) asks once and serves the ground
worker's thread only; its `send_message` is in the always-ask class.

### Google: Gmail and Calendar (Claude, Muse)

- **Route.** Google's own MCP servers, which Trek's integrations catalog already lists (Gmail
  `gmailmcp.googleapis.com/mcp/v1`, Calendar `calendarmcp.googleapis.com/mcp/v1`), signed in with
  the OAuth client the owner makes in Google Cloud (`Access::OwnClient`). Google's documented
  Gmail MCP flow creates drafts; whether it can send isn't stated. Its scopes include readonly,
  compose, modify and settings.basic.
- **Allowed.** Google exempts **personal use** from app verification: the owner is the only user and
  clicks through the "unverified app" screen. `gmail.send` is a *sensitive* scope;
  `gmail.compose`, `modify` and `readonly` are *restricted*.
- **Watch out.**
  - An external client left in **Testing** gets refresh tokens that expire after **7 days**, so
    the bots would lose Gmail weekly. Put the client in Production as an unverified
    personal-use app.
  - Restricted scopes normally need a yearly CASA assessment when data passes through a third-party
    server. Google's text doesn't say whether that applies to a one-person app whose mail goes to
    a cloud model. Treat it as unresolved: keep to personal use.
  - Claude Code's own claude.ai Gmail connectors (four accounts) carry `send_message`, `forward`
    and `trash_*`. Phase 1 keeps them out of bot sessions; until then, a deny rule on those tool
    names.
- **Sources:** [Gmail scopes](https://developers.google.com/workspace/gmail/api/auth/scopes),
  [restricted scopes](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification),
  [sensitive scopes](https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification),
  [verification exceptions](https://support.google.com/cloud/answer/7454865),
  [7-day tokens](https://developers.google.com/identity/protocols/oauth2),
  [Workspace MCP servers](https://developers.google.com/workspace/guides/configure-mcp-servers).

### LinkedIn (Claude): drafts; posting only through the API

- **Route.** Self-serve "Open Permissions" only:
  - Sign In with LinkedIn (OpenID Connect);
  - **Share on LinkedIn** (`w_member_social`): post, comment and like as the signed-in member,
    150 requests a day.
  - Community Management is vetted and meant for company pages. Reading a member's posts
    (`r_member_social`) is closed.
  - There's **no API for profile edits, messages, connection requests or job applications**.
- **Forbidden** (User Agreement §8.2, in force since 3 Nov 2025): "use bots or other unauthorized
  automated methods to access the Services, add or download contacts, send or redirect messages",
  or to create, comment on, like or share posts, or "drive inauthentic engagement"; scraping;
  browser extensions that automate activity, which risk restriction. **Automated connection
  requests, messages, profile edits and Easy Apply are all forbidden.** Driving linkedin.com from
  Trek's Browser or computer use would break the terms too.
- **So:** Claude drafts profile edits, posts and messages. The owner edits and sends them himself.
  Posting approved text through Share on LinkedIn, one card per post, is the only automated step
  the terms allow. **Decided: drafts only (D6)**; no LinkedIn app is requested.
- **Sources:** [User Agreement](https://www.linkedin.com/legal/user-agreement),
  [automation help](https://www.linkedin.com/help/linkedin/answer/a1341387),
  [getting access](https://learn.microsoft.com/en-us/linkedin/shared/authentication/getting-access),
  [Share on LinkedIn](https://learn.microsoft.com/en-us/linkedin/consumer/integrations/self-serve/share-on-linkedin).

### Indeed (Claude): search only

- **Route.** No job-seeker API. Indeed's own MCP is in beta and runs **only as a Claude connector**,
  signed in with Indeed: Job Search, Job Detail, Get Resume, Get Company Data. It gives the
  application link and **doesn't apply**. (It failed to connect in this session with a rate
  limit, so its live tool list wasn't read.)
- **Forbidden** (terms of 2026-09-29): "Use of any automation, scripting, or bots to automate the
  Indeed Apply process outside of Indeed's official vendors and tooling is prohibited", and no
  "automated system (bots, scrapers, spiders, AI or Agentic AI)" to access or submit content
  without written permission. A "Permitted AI Connector" is allowed, with those rules still in force.
- **So:** Claude searches and reads through the connector and prepares a cover letter and
  answers. The owner applies on Indeed himself (D7).
- **Sources:** [terms](https://www.indeed.com/legal), [Indeed MCP](https://docs.indeed.com/mcp),
  [connector](https://claude.com/connectors/indeed).

### ZipRecruiter (Claude): prepare, then submit behind a card

- **Route.** No public job-seeker API. The official Claude connector is the route. The live
  connector on the owner's account offers `search_jobs`, `get_profile`, `update_profile`,
  `get_resume`, `upload_resume`, `create_application` ("does NOT submit") and
  `submit_application` ("on behalf of the signed-in jobseeker"). The public listing shows only
  search.
- **Allowed.** The tool descriptions require sending only what the jobseeker gave ("never invent
  one"). They state no explicit confirm-before-submit step: Trek's card is that step.
  `update_profile` and `upload_resume` are in the always-ask class; `submit_application` is denied
  for every bot (D7): Claude prepares with `create_application`, and the owner submits on
  ZipRecruiter himself.
- **Forbidden.** Crawling and scraping by bots and automated downloading **(secondary: the terms
  page sits behind Cloudflare and couldn't be read)**.
- **Sources:** [connector](https://claude.com/connectors/ziprecruiter),
  [terms](https://www.ziprecruiter.com/terms) (not readable here).

### GitHub: Grok's Analyst and Claude's personal profile

- **Route.** REST or GraphQL with a fine-grained token (5,000 requests an hour; secondary limits of
  about 80 content-creating requests a minute and 500 an hour). Or GitHub's official MCP server
  (`api.githubcopilot.com/mcp/`, or local with `--read-only`), which the catalog already has.
- **Allowed.** A person automating their own account's work. GitHub also allows one free machine
  account per person for automated tasks, with the owner responsible for it.
- **Forbidden.** Accounts registered by bots; "automated excessive bulk activity and coordinated
  inauthentic activity"; automated starring or following; sharing tokens to get round limits.
- **So:** Claude opens pull requests on the profile repo only and merges nothing. Analyst keeps
  its read-mostly PAT on dokyit/Trek. Comments go out only after the owner's yes.
- **Sources:** [terms](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service),
  [acceptable use](https://docs.github.com/en/site-policy/acceptable-use-policies/github-acceptable-use-policies),
  [rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api),
  [MCP server](https://github.com/github/github-mcp-server).

### X (Grok Bot)

- **Route.** Grok Bot's own X access, in xAI's cloud, as now. The X API, if Trek ever posts
  itself, is now **pay-per-use**:
  - reading a post costs $0.005;
  - creating a post costs $0.015, or **$0.20 with a link**;
  - reading the account's own data costs $0.001;
  - $20 of credit comes with the first purchase.
  - Basic and Pro no longer appear on the pricing page **(secondary on when they went)**.
- **Allowed.** Posting through the API. Automated replies only to users who engaged first, once per
  interaction, honouring opt-outs. An account that posts automatically must turn on the
  "Automated" label and name its operator.
- **Forbidden.** Auto-liking and bulk liking, automated following, keyword-triggered auto-replies,
  duplicate or bulk posts, scraping and browser automation.
- **So:** keep the rule that the owner posts each approved draft himself. Then @trekdesktop isn't
  an automated account and needs no label. If he ever wants Trek to post, it's one card per post
  and about $0.20 each with a link. **Decided: no X API for now (D8)**; Grok Bot covers X.
- **Sources:** [pricing](https://docs.x.com/x-api/getting-started/pricing),
  [developer guidelines](https://docs.x.com/developer-guidelines),
  [automation rules](https://help.x.com/en/rules-and-policies/x-automation),
  [automated labels](https://help.x.com/en/using-x/automated-account-labels).

### Reddit (Grok Bot or the R&D desk): read only, if approved

- **Route.** An OAuth "script" app, 100 queries a minute. Since the **Responsible Builder Policy**
  (Nov 2025) every API use needs explicit approval first. Approval for personal scripts is
  reportedly often refused, and reported dates for closing new requests are unconfirmed
  **(secondary)**. Reddit points non-commercial builders to Devvit.
- **Allowed.** Registered, transparent apps. Registered bots carry an [App] label.
- **Forbidden.** Masking as a human, vote or karma manipulation, evading bans, unregistered access.
- **So (D8):** no Reddit API for now. Scout finds Reddit threads through web search. No bot ever posts or comments; the owner replies himself.
- **Sources:** [Responsible Builder Policy](https://support.reddithelp.com/hc/en-us/articles/42728983564564-Responsible-Builder-Policy),
  [Data API wiki](https://support.reddithelp.com/hc/en-us/articles/16160319875092-Reddit-Data-API-Wiki),
  [don't break the site](https://support.reddithelp.com/hc/en-us/articles/360043512931-Don-t-break-the-site),
  [Reddit rules](https://redditinc.com/policies/reddit-rules).

### Sentry, App Store Connect, developer news (the R&D desk)

- **Sentry:** the official Sentry MCP (in the catalog), read tools only, on this Mac.
- **App Store Connect:** Trek's own asc-mcp, whose publishing tools already wait on the strict
  card. The R&D desk is granted its read tools only.
- **Developer news:** Grok's web search, or the catalog's search servers (Exa, Brave, Kagi).
- None of these keys leaves the Mac. Grok gets the redacted digest.

## 5. School work

The ground worker (and Muse for planning) **helps the owner organise and learn**:

- reads assignment lists and due dates from the school's calendar feed or LMS export, read-only;
- keeps a deadline calendar and reminders (a week, two days and the evening before);
- breaks a project into steps with dates, and nudges;
- finds and summarises sources, explains concepts, quizzes him (the Study partner role already
  does this, with its daily review), checks his own drafts for clarity and citation format;
- writes **study material and outlines for him to review**, clearly labelled as such.

**No bot completes and submits graded work on the owner's behalf. This is permanent (D12), not a
setting.** No bot writes an assignment,
essay, exam or problem set to be handed in as his, logs in to a school portal to submit, takes a
quiz or exam, or posts in a graded discussion. The ground worker gets no submit tool for any
school system, and the classifier refuses (not asks) any school submission. Whether and how much
AI help a course allows is set by the course and the school; the bot asks him to check the
syllabus when he asks for help with a graded piece, and keeps drafts in his folder for him to
rewrite in his own words. Universities commonly treat AI-completed work submitted as one's own,
without the instructor's written permission, as misconduct (for example
[Stanford](https://communitystandards.stanford.edu/generative-ai-policy-guidance) and
[Toronto](https://www.utm.utoronto.ca/academic-integrity/students/generative-ai)).

## 6. Phases

Sizes: **S** about 2 agent-days, **M** about a week, **L** two to three weeks, each with tests
and a verify-trek pass. Phases 1 and 2 are the foundation; 3 to 5 can then run in parallel.
Adjusted 2026-12-10 to the owner's decisions below.

| Phase | What | Size | Depends on |
|---|---|---|---|
| **0. Owner setup** (no code) | A **new** Telegram bot from BotFather for the ground worker; @Claudetob_agent_bot is left alone (D3). The Google OAuth client in Trek set to Production as an unverified personal-use app (Testing tokens expire every 7 days), then each Google account he wants signed in. Microsoft 365 sign-in for each Outlook calendar. Fine-grained GitHub token for the profile repo. The school's calendar and assignment feed addresses (D12). In Grok Bot: a new Lead routine for Muse's tasks with the reply block, and the "Muse requests" webhook deleted (D13). No LinkedIn app, X API or Reddit API (D6, D8). | S (owner) | — |
| **1. Least privilege per bot** | `TrekBot` gains an access level of its own (default Ask; no longer copied from the composer's `draft_prefs`) and a tool grant list. Bot threads start Claude Code with `--strict-mcp-config` and only the granted servers, and keep claude.ai connectors out (to verify how). Permission rules can be scoped to a bot. **Several accounts of one integration** (Gmail, Google Calendar, Outlook), each its own named sign-in a bot can be granted (D5). `trek_core::staff::classify` for the always-ask list, fail closed, with three refusals rather than asks: job-application submits (D7), LinkedIn writes (D6) and school submissions (D12). Owner-voice send cards can't be answered from Telegram (D4). Per-bot browser profile (revive `trek/bots-browser-profile`). | L | 0 |
| **2. Staff bus + Staff view** | Envelope, bus file and hash-chained audit, delivery to Trek bots and to Grok Bot (`kind: task`, to the new Lead routine), guards and limits ($5 a day per bot, $15 in all, 6 Grok runs an hour: D10), Pause staff, the **Staff** view with role names (D11) and its trail. **Muse as a Trek bot** (D1) with `staff_send`/`staff_read`/`staff_status`; external answers reach it as marked quotes (D2). Live check: a request that fans out to three bots, a loop that's refused, a cap that pauses. | L | 1 |
| **3. Ground worker: Apple bridge and calendars** | A signed Swift helper inside Trek (`trek-apple`, MCP over stdio): Apple Contacts, EventKit Calendar (iCloud included) and Reminders, **Messages send only** via the Messages scripting dictionary (D9; no Full Disk Access). Google and Outlook calendars through their servers, all readable, writes behind the cards, one route per calendar. The new Telegram bot wired to it; school feeds read-only; deadline reminders. | L | 1 |
| **4. PR desk (Claude)** | CV source file and drafts folder; Gmail read+draft on each added account; GitHub profile PRs; ZipRecruiter/Indeed search, ZipRecruiter `create_application` to prepare, the owner submits (D7); weekly profile check; LinkedIn drafts only (D6). | M | 1 |
| **5. Marketing/R&D feed** | R&D desk routine: Sentry + ASC + GitHub digest → Lead as a `task`; Muse's tasks to the new Lead routine (D13); Lead's drafts land in Needs you. X stays with Grok Bot; Reddit through Scout's web search (D8). | M | 2 |
| **6. Event triggers** | Staff tasks on events: a new Sentry issue above a threshold, a new recruiter email, a deadline within 48 h, a calendar conflict. | M | 2 |

Dropped with the decisions: Muse in MausBot (route A, D1), LinkedIn posting through Share on
LinkedIn (D6), Reddit and X API access (D8), reading texts (D9).

### Decisions (owner, 2026-12-10)

| # | Decision |
|---|---|
| **D1. Muse's home** | **A Trek bot.** MausBot stays a connected platform; Muse isn't moved there. |
| **D2. External answers to Muse** | **Allowed, as clearly marked quoted text**, to Muse only. Never handed to Claude or the ground worker except as a task Muse writes itself. |
| **D3. The Telegram bot** | **A new Telegram bot for the ground worker.** @Claudetob_agent_bot is left alone; Trek never takes it over. |
| **D4. Approving sends in his name** | **Mac and phone only.** Texts and emails in the owner's name can't be approved from Telegram buttons; the chat says the card waits on the Mac or phone. |
| **D5. Accounts** | **Several accounts of each kind can be added.** Gmail: any number of Google accounts the owner adds. Calendars: Apple (EventKit, iCloud included), Google Calendar and Outlook/Microsoft 365, all readable, writes per the approval rules. Contacts: Apple Contacts only. |
| **D6. LinkedIn** | **Drafts only.** The owner edits, posts and messages himself; no LinkedIn app or API. |
| **D7. Job applications** | **Claude prepares, the owner submits.** No bot submits an application anywhere; ZipRecruiter `submit_application` is denied. |
| **D8. X and Reddit** | **No paid X or Reddit API for now.** Grok Bot covers X; Reddit through web search. |
| **D9. Texts** | **Send-only.** No reading of Messages; Trek doesn't ask for Full Disk Access. |
| **D10. Budgets** | **$5 a day per bot, $15 a day in total, 6 Grok runs an hour.** |
| **D11. Words in the UI** | **"Staff" and the role names** (Chief of staff, Marketing & R&D, PR, Ground worker), superseding the 2026-11-29 rule for these words. |
| **D12. School** | **The ground worker reads the school calendar and assignment feeds.** No bot completes or submits graded work, **permanently**. |
| **D13. Muse → Lead** | **Through Trek, to a new Lead routine.** The direct "Muse requests" webhook is retired. |
