# Google's agents: Gemini CLI and Antigravity

People have had their Google accounts suspended for using Antigravity or Gemini through
third-party apps on personal Google plans. Trek shouldn't be the reason anyone is banned.
So when Gemini CLI or Antigravity is signed in with a **Google account**, it runs only in
**threads you drive yourself**. Trek refuses every other path. On a **Gemini API key** these
limits don't apply.

Picker and Settings line: *"Personal Google plans: for your own threads only, not bots or
schedules."*

Code: `crates/trek-core/src/google.rs` (`kind`, `sign_in`, `check`, `refusal`). Tests:
`crates/trek-app/tests/google_agents.rs` and the tests in `google.rs`.

## What Google says

Sources were read on 2026-11-29. Quotes are short; follow the links for the full text.

| Source | What it says |
| --- | --- |
| [Antigravity Terms](https://antigravity.google/terms/), section 6 | "Using third party software, tools, or services to access the Service" is a breach. It "may be grounds for suspension or termination of your Antigravity and/or Gemini CLI accounts." |
| [Antigravity FAQ](https://antigravity.google/docs/faq/) | Third-party software with an Antigravity login "is a violation of our Terms of Service". "Wrapping `agy` inside third-party coding agents or applications, or automating account rotation, is not supported under consumer plans." For third-party agents, use "a Gemini Enterprise or Google AI Studio API key." `agy -p` "is intended for direct scripting and CI workflows." |
| [Ban and appeal policy](https://github.com/google-gemini/gemini-cli/discussions/20632) (Gemini CLI maintainer, 2026-02-27) | Bans are for tools that "harvest or piggyback on Gemini CLI's OAuth authentication". Antigravity bans "also blocked access to Gemini CLI and Gemini Code Assist". An appeal form reinstates accounts; a second violation is a permanent ban. |
| [T3 Code / ACP clarification](https://discuss.ai.google.dev/t/conflicting-guidance-on-using-t3-code-with-personal-google-ai-subscriptions/197131) (Google staff reply, 2026-11-02) | The "official, unmodified `antigravity-acp` binary inside an ACP-compatible client" with its native sign-in, "for single-user interactive development is supported and permitted". Tools that "extract or reuse Antigravity OAuth credentials" are not. Anything that doesn't use the unmodified runtime "must use a Gemini Enterprise configuration or a Google AI Studio API key". In general ACP clients, model choice is "scoped only to the Gemini models included in your plan". |
| [Delegation clarification](https://discuss.ai.google.dev/t/tos-clarification-is-human-supervised-codex-to-antigravity-acp-delegation-permitted/200697) (Google staff reply, 2026-11-16) | "The restriction depends on which application initiates and orchestrates the session." Codex or Claude Code delegating to `agy acp` is "not supported under consumer plans—even with human-in-the-loop approval—and can trigger automated account suspension." Use an API key from Google AI Studio or Vertex AI instead. |
| ["Harness" clarification](https://discuss.ai.google.dev/t/please-let-us-use-our-antigravity-subscriptions-in-other-harnesses/200453) (Google staff reply, 2026-11-25) | "wrapping `agy` inside third-party coding agents on consumer plans—is not permitted." Antigravity CLI's built-in `agy acp` server is the official way in. For third-party agents, use "a Gemini Enterprise or Google AI Studio API key." The same staff member repeated this on [2026-11-20](https://discuss.ai.google.dev/t/please-allow-personal-use-of-antigravity-subscriptions-in-third-party-coding-tools/202740): proxies are out "even for personal use". |
| [Gemini CLI terms](https://geminicli.com/docs/resources/tos-privacy/) (updated 2026-04-10) | With a Google account, Google's terms for Gemini Code Assist apply. With a Gemini API key, the Gemini API terms apply; with Vertex AI, the Google Cloud terms. "Directly accessing the services powering Gemini CLI" with third-party software is a violation. For unpaid and Google One users, "Gemini CLI was replaced by Antigravity CLI on June 18th, 2026." |

**Reading.** Trek connecting to Google's own, unmodified ACP server (`agy acp`, `antigravity-acp`,
Gemini CLI's ACP mode), signed in through Google's own browser login, with one person chatting,
is what Google calls supported. Everything that makes the session something other than the user's
own is out on a personal plan. That covers:

- another agent starting it or writing to it;
- a schedule, a loop, a bot or a plugin driving it;
- Trek sending it messages by itself;
- copying its sign-in;
- rotating accounts.

None of the sources speak to commercial apps on users' personal plans. Trek doesn't resell or
proxy Google's service: each user runs Google's own program, on their own machine and account.

## Every path, and what Trek does

A *personal plan* is Antigravity (always), or Gemini CLI signed in with a Google account. An
*API key* is Gemini CLI set to `gemini-api-key` or `vertex-ai` (see "How Trek tells" below).

| Path | Personal plan | API key | Where |
| --- | --- | --- | --- |
| A thread the user starts and types in, on the Mac, the phone or another machine | Allowed | Allowed | — |
| Signing in (Settings › Agents › Sign in, onboarding) | Allowed: the agent's own browser login through ACP `authenticate`. Trek never sees the token. | Allowed | `trek-agents/src/acp.rs` `acp_authenticate` |
| `delegate_task` from another agent (a sub-agent) | **Blocked** | Allowed | `workspace/orchestrate.rs` `delegate` |
| `/consult`, the Consult menu, an arena or its judge naming the agent | **Blocked**; left out of the menu and the arena | Allowed | `composer.rs` `consult_refusal`, `consult_agents`, `arena_options`; `ide/ai/commands.rs`; `remote/commands.rs` |
| `start_thread` from another agent | **Blocked** | Allowed | `workspace/lineage.rs` `start_agent_thread` |
| `send_to_thread` to its thread | **Blocked** | Allowed | `lineage.rs` `send_to_thread` |
| `handoff` to it | **Blocked** | Allowed | `lineage.rs` `handoff` |
| Its own thread using Trek's sub-agent tools (`delegate_task`, `start_thread`, consult) | **Blocked**: no orchestration tools; the transcript tools stay. The sub-agents' reports would come back to it by themselves. | Allowed | `orchestrate.rs` `session_mcp`, `consult_unavailable`; `delegate`/`start_agent_thread` (`Driver::Orchestrator`) |
| `list_models` (what other agents see they can use) | Left out, listed under `not_offered` with the reason | Listed | `orchestrate.rs` `list_models` |
| Resume at a usage limit's reset ("Resume at reset", Settings › On usage limit › Resume) | **Blocked**: the pause lifts, and anything queued goes back to the composer | Allowed | `workspace/limits.rs` (`held_from_schedules`) |
| "Wrap up" message near a usage limit | **Not sent** | Sent | `limits.rs` `wrap_up` |
| Resume by itself after a quit or crash (Settings › Resume interrupted chats) | **Not by itself**: offered for the user to resume | Allowed | `workspace/resume.rs` `resume_at_launch` |
| A plugin's `threads:send` | **Blocked** | Allowed | `plugins/mod.rs` `send_to_thread` |
| Trek's own bots (Bots): a bot's conversations, its routine on a schedule, its follow-up messages | **Blocked**: not offered as a bot's agent, refused when a bot is made or changed to use it, and a bot that falls back to it as the default agent doesn't start and says why | Allowed | `workspace/bots.rs` `bot_agents`, `bot_add_trek`, `bot_configure`, `bot_start_thread`, `bot_send` |
| Bots on other platforms (Telegram, Manus, OpenAI, xAI, Grok Bot, OpenAI-compatible) | Not affected: they run on their own services, never on a Google agent in Trek | — | — |
| Routines and events | A bot's routines and events are checked as bots (above). A usage-limit resume is checked as `Driver::Schedule`; any other scheduled run must call `check` too | — | — |
| Several accounts, rotation | **None**: accounts exist only for Claude Code, Codex and Grok Build (`accounts::supported`) | — | `trek-core/src/accounts.rs` |
| History import from `~/.gemini` | **None**: Trek imports Claude Code, Codex and OpenCode history only | — | `trek-core/src/import` |
| Reading, copying or forwarding Google sign-in files | **Never**. A test fails if any code names one. | — | `trek-parity/tests/google_sign_in_files.rs` `no_code_reads_googles_sign_in_files` |
| Machines (another computer's Trek) | The other Trek applies the same checks to its own agents | Same | — |

Each refusal says, in one line: who is on a personal Google plan, that Google doesn't allow the
path, what to use instead (Trek's Gemini API agent, Gemini CLI on an API key, or another agent),
and a link here.

## How Trek tells an API key from a personal plan

- **Which agents are Google's** (`google::kind`):
  - Trek's built-in Antigravity CLI (`acp:antigravity`);
  - the ACP Registry's Google Antigravity (`antigravity-acp`) and Gemini CLI (`gemini`);
  - any agent the user added that runs `agy`, `antigravity`, `gemini` or `@google/gemini-cli`.
- **Antigravity** signs in with a Google account only, so it's always treated as a personal plan.
- **Gemini CLI** counts as on an API key only when every one of its settings files that says how
  it signs in says `gemini-api-key` or `vertex-ai`, and at least one does. The files are the
  system's, `~/.gemini/settings.json` and the project's `.gemini/settings.json`. Trek reads only
  `security.auth.selectedType` (or the older `selectedAuthType`) from them; these files hold
  settings, not sign-ins.
- If a file says anything else (`oauth-personal`, Cloud Shell, machine credentials), can't be
  parsed, or nothing says anything, Gemini CLI counts as a personal plan. Gemini CLI then asks
  for Google's login.
- Trek's Gemini API agent (Settings › Models, `direct:gemini`) is pay-as-you-go and isn't
  limited at all.

## Not covered by Trek

- **Antigravity's non-Gemini models.** Antigravity's own `agy acp` lists Claude and GPT-OSS
  models for some plans. Google's 2026-11-02 reply says that in general ACP clients, model choice
  is scoped to the Gemini models in your plan. Trek shows what `agy` offers; picking a non-Gemini
  model there is the user's call.
- **What Google does next.** Google may loosen this; a forum post reports Google planning a
  "first step" on 2026-12-02. If it does, update this page and `google.rs`, and keep the API-key
  path as it is.
