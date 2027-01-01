# Prompt budget: what Trek adds to every request

Trek adds text to every request a vendor agent makes: its notes (what Trek can render, the recap
rule, the project's verification skill) and its MCP servers (server instructions and tool
schemas). This doc measures that overhead per agent, records live usage from Claude Code and
Codex, and names the tests that hold it to a budget.

Measured 2026-10-31 on Trek 0.4.28 with Claude Code 2.1.316 (Opus 5.5) and Codex CLI 0.166.0
(gpt-6-astra).

## What Trek sends

| Piece | Where it comes from | Claude Code | Codex | OpenCode, ACP agents (Grok Build, Copilot, Droid) | Direct models |
| --- | --- | --- | --- | --- | --- |
| Notes | `Workspace::session_notes` → `agent_notes` (crates/trek-app/src/workspace.rs) | `--append-system-prompt`, every launch | wrapped in `<trek-project-notes>` around the first message | same as Codex | system prompt |
| MCP servers | `Workspace::mcp_servers` + `session_mcp` (trek-app), served by `trek-mcp <family>` | `--mcp-config` | `mcp_servers` in `thread/start`'s config | ACP `mcpServers` | two tools, `mcp_list` and `mcp_call`, and one line naming the servers: their schemas stay out of the request |
| Trek's skills folder | `trek_core::skills::shipped_root()` | `--add-dir` | not passed | not passed | not passed |
| Tool-search line | `trek_agents::tool_search_note`, added by `message_notes` | not added | after the notes, naming the Trek servers handed over | not added | not added |

The notes, in order (each goes in only when its setting is on, every one is on by default):

1. `trek_core::visualization::AGENT_INSTRUCTIONS`: the `trek-viz` spec and TeX math. Always.
2. `trek_core::artifact::AGENT_INSTRUCTIONS`: `trek-html` artifacts (General › Interactive artifacts):
   when to write one, and the built-in skills with the rules (`trek-html`) and the card recipes,
   then where Trek's skills folder is.
3. `trek_core::media::AGENT_INSTRUCTIONS`: the video watcher (Tools › Video, and only when trek-mcp is in the build).
4. `trek_core::verification::instructions`: the project's verification skill, when it has one.
   Beside the notes above, every session gets `trek_core::session_log::AGENT_NOTE` (its thread's
   transcript to search) and `trek_core::plugins::agent_note()`, two sentences naming the built-in
   `trek-plugin` skill for "make Trek look like…" and "add … to Trek" (a look is a plugin), with
   the exact plugins folder and the rule that Trek's plugins are not Claude Code's mods (about
   330 chars with a Mac's path; the theme note of 2026-11-13 was 79, and this replaces it; counted
   in the budgets).
5. `trek_core::changes::RECAP`: the Done / Still to do / Found recap (General › Ask for a recap), not for advising sub-agents or side chats.
6. Codex only: one line naming the Trek servers the session was handed, since Codex shows the model
   neither their tool names nor their instructions (see "Codex, live"): "Trek's tools (the browser,
   the user's iPhone, the iOS Simulator, watching video, sub-agents and threads) are MCP servers you
   reach with a tool search: look there before saying you can't."

MCP servers by default: trek-simulator (only where Xcode's `simctl` is, `detect::has_simulator`),
trek-android (only where there's an Android SDK with adb, `android::find_sdk`; see "2026-12-10:
Android"), trek-video, trek-browser, trek-phone (`phone_status` alone until an iPhone has been connected; see
"2026-11-14"), trek-orchestrate (64 tools; 50 without the simulator). Everything on adds trek-computer (Tools › Computer use, background mode by default): 67
tools. Figma's desktop server (off by default) and the user's own MCP servers are theirs and aren't
counted here. Trek writes no CLAUDE.md, AGENTS.md or skill listing for the agent: the skills folder
it passes with `--add-dir` isn't a `.claude/skills` folder, so Claude Code only notes the folder.

## Method

- Notes: `TREK_PROMPT_DUMP=<dir> cargo test -p trek-app --lib prompt_budget` writes the notes exactly
  as `agent_notes` assembles them (default settings; with a verification skill; with every optional
  note off; and wrapped for message-carried agents by `trek_agents::instructions_prompt`).
- MCP: each `trek-mcp <family>` binary was started and sent `initialize` and `tools/list` over stdio,
  as any MCP client does; the server instructions and tool list are what it answered.
- Tokens: tiktoken 0.14.0, `o200k_base` (Codex's tokenizer; Anthropic's differs, see the live numbers).
  Tool schemas counted as compact JSON, either as MCP returns them or as an OpenAI function
  (`{"type":"function","name":"mcp__trek-x__tool","description":…,"parameters":…}`), the shape
  OpenCode and other non-deferring agents send. chars/4 is a rough cross-check: 3,512 chars of
  default notes is 878 by chars/4 against 952 tokens.
- Live: `claude -p "say hi" --output-format json --strict-mcp-config` with and without
  `--append-system-prompt-file <notes>`, `--mcp-config <trek-mcp servers>` and `--add-dir <skills>`;
  `codex exec --json --ignore-user-config -m gpt-6-astra "say hi"` with `-c mcp_servers.trek-*`
  overrides and the wrapped notes before the prompt. `--strict-mcp-config` and
  `--ignore-user-config` keep the user's own servers and plugins out: without them Claude Code's
  baseline flipped between 38,126 and 44,713 tokens on identical runs (the user's claude.ai
  connectors connecting in time or not). Each configuration ran two or three times; the numbers
  below repeated to within a few tokens unless noted.

## Notes (o200k tokens)

| Piece | Before | After | Chars before → after |
| --- | ---: | ---: | --- |
| Visualization (`trek-viz` spec, math) | 591 | 481 | 1,997 → 1,595 |
| Artifacts (`trek-html`) | 285 | 275 | 1,155 → 1,095 |
| Video | 89 | 80 | 364 → 321 |
| Verification skill (this repo's) | 108 | 108 | 442 |
| Recap | 137 | 116 | 599 → 495 |
| **Default** (no verification skill) | **1,102** | **952** | 4,121 → 3,512 |
| With a verification skill | 1,210 | 1,060 | 4,565 → 3,956 |
| Every optional note off | 591 | 481 | |
| `<trek-project-notes>` wrapper (Codex, OpenCode, ACP) | +14 | +14 | |
| Codex's tool-search line, default servers / with computer use | | +44 / +47 | about 200 |
| **Codex's first-message notes, default** | 1,116 | **1,010** | 3,745 |

## MCP servers (o200k tokens)

"Names" is the deferred-tool list Claude Code shows instead of schemas (`mcp__trek-x__tool`, one
per line). "Schemas" are the tools as MCP JSON, "function wire" as an OpenAI function.

| Server | Tools | Instructions before → after | Names | Schemas before → after | Function wire before → after |
| --- | ---: | --- | ---: | --- | --- |
| trek-computer (in front) | 10 | 128 → 128 | 104 | 1,025 → 1,025 | 1,125 → 1,125 |
| trek-computer (background, the default mode) | 10 | 218 → 196 | 104 | 1,179 → 1,179 | 1,279 → 1,279 |
| trek-simulator | 12 | 141 → 141 | 135 | 1,169 → 1,142 | 1,289 → 1,262 |
| trek-video | 1 | 134 → 54 | 9 | 273 → 273 | 282 → 282 |
| trek-orchestrate | 11 | 163 → 163 | 132 | 2,137 → 2,049 | 2,258 → 2,170 |
| trek-browser | 18 | 190 → 183 | 180 | 1,517 → 1,517 | 1,679 → 1,679 |
| trek-phone | 15 | 337 → 252 | 156 | 1,458 → 1,458 | 1,593 → 1,593 |
| **Default** (no computer use) | 57 | **965 → 793** | 612 | 6,554 → 6,439 | **7,101 → 6,986** |
| **Everything on** (+ computer, background) | 67 | **1,183 → 989** | 716 | 7,733 → 7,618 | **8,380 → 8,265** |

Since this table (2026-11-09, counted in characters, not measured again in tokens): trek-phone has
17 tools. `phone_elements` and `phone_wait` are new, `phone_tap` takes a `ref`, and its instructions
say to read elements first and take a screenshot when looks matter. Instructions 1,178 → 1,475
characters, schemas 6,033 → 7,413 (about +75 and +345 tokens by chars/4); the `phone` budget and
`ALL_CHARS` in `prompt_budget` (`crates/trek-mcp/src/main.rs`) were raised to that plus headroom.
Then the iPhone's outline moved onto the one computer use and the Simulator share: its descriptions
say `frame` as theirs do, and `phone_elements` takes `interactive_only` and `max` beside `filter`
(the outline's own cap line names them). Instructions 1,475 → 1,504, schemas 7,413 → 7,502; no
budget moved.

## Per agent, per request

Estimates in o200k tokens, then what the vendor reported live.

| Agent | What Trek's additions reach the model as | Default before → after | Everything on before → after | Live, default before → after | Live, everything on before → after |
| --- | --- | --- | --- | --- | --- |
| Claude Code | notes + server instructions + deferred tool names | 2,679 → 2,357 | 3,001 → 2,657 | **+4,081 → +3,595** | **+4,545 → +4,030** |
| Codex | notes and the tool-search line in the first message | 1,116 → 1,010 | 1,116 → 1,013 | **+1,116 → +1,010** | **+1,116 → +1,010** (line listed the default servers) |
| OpenCode, ACP agents | notes in the first message + every tool schema (+ instructions, if the agent passes them on) | 8,217 → 7,952 (9,182 → 8,745) | 9,496 → 9,231 (10,679 → 10,220) | not measured | not measured |
| Direct models | notes in the system prompt, and `mcp_list` and `mcp_call` (about 170) in place of every server's schemas | 952, on top of the harness's own 1,080 (about 200 system prompt, 880 for eight tools; chars / 4, guarded by `the_harness_prompt_stays_small`) | same | not measured | not measured |

### Claude Code, live

`usage` input tokens (`input_tokens + cache_creation_input_tokens + cache_read_input_tokens`), with
`--strict-mcp-config`:

| Run | Before | Δ | After | Δ |
| --- | ---: | ---: | ---: | ---: |
| Bare `claude -p "say hi"` | 37,913 | | 37,914 | |
| + notes | 39,508 | +1,595 | 39,272 | +1,358 |
| + `--add-dir` skills folder | 37,954 | +41 | 37,956 | +42 |
| + default MCP servers | 40,361 | +2,448 | 40,109 | +2,195 |
| Trek's default (all three) | 41,994 | **+4,081** | 41,509 | **+3,595** |
| Everything on (+ computer use) | 42,458 | **+4,545** | 41,944 | **+4,030** |

Claude Code defers MCP tool schemas: the MCP delta (2,195) matches the instructions plus the tool
names (793 + 612 o200k, times Anthropic's ratio), not the 6,439 tokens of schemas. Anthropic's
tokenizer counts Trek's text at about 1.4 to 1.5 times o200k.

How much is cache-read in practice: the notes sit in the stable part of the system prompt, so even
the first request of a new process reads them from cache (`cache_read_input_tokens` rose from
25,847 to 27,438 with the notes, exactly their size). The MCP instructions and tool names sit in a
later block that each new process writes once (`cache_creation` 14.3k against 12.1k bare). A
session run as one process, which is how Trek runs Claude Code, then reads everything: in a
three-turn session the third request read 41,521 tokens and wrote 15. So after a session's first
request, all of Trek's ~3.6k is billed as cache reads.

### Codex, live

| Run | Before | After the trims | With the tool-search line |
| --- | ---: | ---: | ---: |
| Bare `codex exec "say hi"` | 18,081 | 18,081 | 18,081 |
| + default MCP servers | 18,081 (+0) | not rerun | not rerun |
| + notes | 19,197 (+1,116) | 19,047 (+966) | |
| Trek's default | 19,197 (+1,116) | 19,047 (+966) | 19,091 (+1,010) |
| Everything on | 19,197 (+1,116) | 19,047 (+966) | 19,091 (+1,010) |

The notes cost exactly their o200k count. MCP servers cost nothing up front: Codex 0.166 defers
every MCP tool behind its tool search and sends neither the schemas, the tool names nor the server
instructions (asked to list its tools, the model answered that further deferred tools, MCP tools
among them, exist but their names aren't shown). Caching is the provider's own and best-effort:
identical one-shot runs read anywhere from 0 to 19,072 of 19,197 tokens from cache. Within a
session the notes are part of the first message, so each later request carries them in its prefix.
Three of the twelve "after" runs reported 18,501 instead of 19,047 for the same input (also without
any MCP server); the cause is Codex's, unexplained.

Does Codex find Trek's tools? Asked with Trek's default servers and notes, without and then with the
tool-search line (one run each, `codex exec --json --ignore-user-config -m gpt-6-astra`):

| Request | Without the line | With it |
| --- | --- | --- |
| "Open https://example.com in Trek's browser and tell me the page title." | calls `trek-browser` `browser_open` | calls `trek-browser` `browser_open` |
| "Which of Trek's tools can you use here? Give their exact names." | searches, lists all 57 | searches, lists all 57 |
| "What's on my iPhone's screen right now?" | calls `trek-phone` `phone_screenshot` | calls `trek-phone` `phone_screenshot` |
| "Boot an iOS simulator and take a screenshot of it." | tries `xcrun simctl` in the shell first, then `trek-simulator` `sim_list` | goes straight to `trek-simulator` `sim_list` |

(`codex exec` refuses MCP calls that need approval under its "never" policy, so each call stopped
there; inside Trek, approvals come to Trek.) So gpt-6-astra searches its tools on its own even
without the line. With the line it went straight to Trek's tool instead of the shell. The line
costs 44 tokens and is for models that search less readily.

## What was trimmed

Nothing was removed that an agent needs to do something; the parsers and tools behave as before.

- **Visualization:** the "Common mistakes (coerced only if unambiguous)" list is gone. It told the
  agent which slips Trek's parser repairs, which doesn't help it write a correct block; the parser
  still repairs them. The one hint that prevented a real slip stays: "A unit goes in `unit`, never in
  `ticks`." −110 tokens.
- **Artifacts:** the sizing and loading sentences say the same in fewer words; "it can't navigate
  away" was implied by "links open in the user's browser". −10.
- **Video:** the note and trek-video's server instructions both said "you can't watch video
  yourself" and what `watch_video` returns, which its tool description also says. The note keeps
  the why and the inline-playback rule (Codex sees only the note); the server instructions keep only
  what the tool description lacks (`start`/`end`, `fps`, the player). −9 and −80.
- **Recap:** the same three parts and rules, shorter. −21.
- **trek-phone instructions:** the Bluetooth / iPhone Mirroring mechanics, how `phone_open_app`
  works and which tools ask first are in the tool descriptions and phone_status; the instructions now
  say each once. −85.
- **trek-computer (background), trek-browser:** tighter wording, same rules. −22, −7.
- **trek-orchestrate tool descriptions:** delegate_task, start_thread, handoff, task_result and
  list_models shortened; "the user sees every sub-agent inline" and "the user is told when it
  finishes too" (things the agent can't act on) dropped. −88 schema tokens.
- **trek-simulator:** the `udid` description repeated on nine tools is shorter. −27 schema tokens.

## 2026-11-09: elements (trek-computer, trek-simulator)

Computer use and the Simulator learned to read the screen as an outline with refs, as the Browser
does: `elements` and `press` for trek-computer (macOS), `sim_elements` and `sim_wait` for
trek-simulator, a `ref` on `click`, `type_text` and `sim_tap`, and waiting for text or an element on
`wait`. The budgets were raised on purpose. Measured as above (tiktoken 0.14.0, `o200k_base`),
"before" from the trek-mcp in the released Trek 0.4.46, which had drifted a little from the tables
above:

| Server | Tools | Instructions | Names | Schemas | Function wire | Chars: instructions, schemas |
| --- | --- | --- | --- | --- | --- | --- |
| trek-computer (in front) | 10 → 12 | 128 → 185 | 104 → 124 | 1,012 → 1,444 | 1,122 → 1,564 | 583 → 804, 4,139 → 5,884 |
| trek-computer (background) | 10 → 12 | 220 → 274 | 104 → 124 | 1,255 → 1,710 | 1,365 → 1,830 | 1,000 → 1,240, 5,245 → 7,087 |
| trek-simulator | 12 → 14 | 141 → 193 | 135 → 157 | 1,125 → 1,491 | 1,257 → 1,631 | 612 → 808, 4,648 → 6,081 |

What it costs each request, in o200k tokens (not measured live):

- Claude Code (instructions and deferred tool names): +74 by default (the Simulator), +148 with
  computer use on.
- OpenCode and ACP agents (every schema): +374 by default, +839 with computer use on, and the
  instructions' +52 and +106 if the agent passes them on.
- Codex: nothing up front (it defers every MCP tool).

What it buys: an outline gives names, states and places exactly where a screenshot leaves them to
be read off pixels, and a press or a tap by ref needs no screenshot before it. An outline's own
cost, measured on two checked live: 645 tokens for a TextEdit document window (28 lines) and 741
for the Simulator's Settings screen (35 lines). That doesn't grow with the window's size as a screenshot's does, so it's the cheaper of the
two for a large window and not for a small one; `filter` and `interactive_only` cut it further.

The wording was cut before the budgets were raised (the first draft was 876 / 6,265, 1,312 / 7,503
and 865 / 6,318 chars): each tool says what only it knows, the server instructions say once how the
pieces fit (elements first, refs, a screenshot when looks matter), and argument descriptions are a
few words. Windows has no elements, so its tool list and schemas are as they were. New budgets
(size plus about 10%): computer 885 / 6,450, computer-background 1,365 / 7,775, simulator
890 / 6,670; all families together 46,200 (44,883 today, with the iPhone's elements: its
family is 1,504 / 7,502 against a budget of 1,620 / 8,150).

## 2026-11-13: the cut after ADEMark

ADEMark (ademark.dev) counts every token an app sends for "hi" and for a real prompt. Trek sends
Claude Code's own request plus about 4.3K tokens of its own on every request, which put it 9th of
14 for "hi" and 12th of 14 for the first request. Cut without taking a capability away:

- **`trek-html`'s rules are a skill** (`crates/trek-core/skills/trek-html/SKILL.md`, shipped with the
  card recipes): its size and height, what it may load, the theme variables and `trek.send` /
  `trek.copy`. The note keeps when to write one and names the skill, and says where Trek's skills
  folder is (Claude Code also has it through `--add-dir`; Codex and the others only from the note).
  275 → 134 o200k.
- **`trek-viz`** stays inline, every type and field as before, with fewer backticks and words.
  481 → 424. **Video** 80 → 51, **recap** 116 → 105.
- **Server instructions** say once what the tool descriptions and the notes don't: phone 345 → 236
  (the routes are `phone_status`'s to say), simulator 193 → 133, browser 183 → 138, orchestrate
  218 → 177 (the transcript tools are the notes' to explain), video 54 → 38. Default families
  together 993 → 722; the tool names (692) are as they were.
- **The simulator's server only with Xcode** (`detect::has_simulator`: `simctl` in the developer
  folder `xcode-select` chose). Without it, its 14 tools did nothing but cost 290 tokens a request.
- **Kept: the iPhone's server on every Mac and PC**, phone or not. Trek keeps no record of a phone
  ever connected to the iPhone tool, and `phone_status` is how an agent tells the user what to do
  to connect one (unlock it, plug it in, pair it as a keyboard): without the server it can't help
  them start.
- **Not done: one `trek-mcp` per session.** A session starts one process per family (five, 2.2 MB
  each). One server holding every family would also rename every tool (`mcp__trek__phone_tap` for
  `mcp__trek-phone__phone_tap`), which the transcript's tool rows, the permission rules users have
  saved, the Simulator's activity reading, the mock and 60-odd tests key on; it would save four
  instruction preambles and about 2 tokens a name (some 150 o200k) and four processes a session.

Measured as in "Method": Claude Code 2.1.323 against a local stand-in for the API (the request
bodies captured, nothing sent to Anthropic), "hi" with `claude -p` and Trek's flags, counted in
o200k without the request's parameters; Anthropic tokens estimated with the live ratios above
(notes ×1.43, MCP ×1.56).

| Request | System | Messages | Trek's additions (o200k) | Anthropic estimate |
| --- | ---: | ---: | ---: | ---: |
| `claude -p` with Trek's flags, nothing added | 1,346 | 2,999 | | |
| Trek's default, before | 2,392 | 4,789 | +2,836 | +4.29K |
| Trek's default, after | 2,154 | 4,518 | **+2,327** | **+3.53K** |
| …on a Mac without Xcode | 2,154 | 4,222 | **+2,031** | **+3.06K** |

18% less on a Mac with Xcode, 28% without. ADEMark's ranks don't move on that alone ("hi" ≈ 42.3K
against Cloudroom's 41.5K for 8th): what's left is mostly the 64 tool names and the `trek-viz`
spec, and Claude Code's own 17K of tools.

Also: Trek's title side call (`trek-agents/src/title.rs`) went with a thinking budget of 31,999
tokens; it now goes with thinking off (`alwaysThinkingEnabled: false`, `MAX_THINKING_TOKENS=0`).

## 2026-11-14: Claude Code's own tools, its tool search, and the iPhone's server

The cut of 2026-11-13 left Claude Code's own request, and ADEMark's numbers hid how much of Trek's
went out in full. Measured as before ("hi", `claude -p` with Trek's flags, `--strict-mcp-config`,
o200k), but against a local stand-in that Claude Code takes for
Anthropic's own API: no `ANTHROPIC_BASE_URL`, `HTTPS_PROXY` at a local proxy that answers
`api.anthropic.com` from the replay server with a throwaway certificate, so the CLI behaves as it
does for a signed-in user (with a custom base URL, 2.1.303 turns its tool search off). Nothing
left the machine. Both the CLI ADEMark ran (2.1.303) and today's (2.1.325).

What was found:

- **Claude Code sends some built-in tools in full that Trek does its own way.** On 2.1.325 these
  go out on every request even with tool search on: `Workflow` 1,295, `ScheduleWakeup` 1,175,
  `ReportFindings` 484 (o200k). On 2.1.303 `EnterWorktree` and `ExitWorktree` (1,547 together)
  too. They are now left out (`--disallowedTools`, `trek_agents::claude::LEFT_OUT_TOOLS`, which
  says why each one), unless Settings › Tools › "Claude Code's workflows and wake-ups" is on
  (`tools.claude_extra_tools`, off by default). A denied tool leaves the request's `tools`.
  Questions, plans, sub-agents and their messages stay: Trek draws or uses each of them.
- **Whether Claude Code defers tools is up to its tool search, and that varies.** With it on, the
  rarely used built-ins (Cron, plan mode, worktrees, notebooks, web, `SendMessage`, `TaskStop`)
  and every MCP tool go as names. With it on `auto`, Claude Code counts the tools first and sends
  them all in full under its threshold: 2.1.303's bare TUI then sends 23 tools, 13,706 o200k,
  which is ADEMark's 17,282 for the Bare CLI at 1.26 Anthropic tokens to one (deferred, it would
  be 7,368, and ADEMark's MCP-heavy apps show their MCP schemas in full too). So on ADEMark's
  machine Claude Code wasn't deferring, and Trek's 64 MCP tools would have gone in full: 7,976
  o200k more on every request, not the names this doc counted. Trek now sets
  `ENABLE_TOOL_SEARCH=true` when the session's requests go to Anthropic's own API and the user
  hasn't chosen a mode (`claude::forces_tool_search`: no base URL, Bedrock, Vertex, Foundry or
  betas-off variable, in the environment or a settings file's `env`). Past a gateway it's left to
  Claude Code, which keeps it off where tool search's blocks may not pass. A user who wants it
  off sets `ENABLE_TOOL_SEARCH=false` in Claude Code's settings, and Trek leaves it.
- **The iPhone's server starts with `phone_status` alone** until an iPhone has been connected:
  usbmuxd lists one when the session starts, or `phone_status` once found one on this computer
  (`TREK_PHONE_SEEN`, a file in Trek's data folder). The agent can still tell the user how to
  connect one. When `phone_status` finds one, trek-mcp sends `notifications/tools/list_changed`
  and lists all 17: checked with Claude Code 2.1.303 and 2.1.325, a tool added that way is found
  by the tool search in the same turn, and Trek's Direct harness lists the server again after the
  call. Instructions and schemas 1,037 + 7,502 chars → 232 + 451; −349 o200k for Claude Code.

| Request ("hi"), o200k | System | Built-in tools | MCP schemas | Messages | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| **2.1.325, Anthropic's API (tool search on by default)** | | | | | |
| Bare CLI, its own TUI | 1,499 | 7,841 | 0 | 2,892 | 12,386 |
| Trek before | 2,229 | 7,944 | 0 | 4,524 | 14,857 |
| Trek after | 2,228 | 4,990 | 0 | 4,167 | **11,543** |
| Trek after, an iPhone connected before | 2,229 | 4,990 | 0 | 4,516 | 11,891 |
| Everything on (computer use), before → after | | | | | 15,256 → 11,945 |
| **2.1.303, tool search on `auto` (as on ADEMark's machine)** | | | | | |
| Bare CLI, its own TUI | 1,468 | 13,706 | 0 | 2,834 | 18,162 |
| Trek before, MCP in full | 2,144 | 13,809 | 7,976 | 3,679 | 27,755 |
| Trek before, if its MCP tools were deferred | 2,197 | 7,471 | 0 | 4,466 | 14,292 |
| Trek after (tool search on) | 2,196 | 4,519 | 0 | 4,109 | **10,986** |

(Totals include the request's parameters, about 150. "Trek before, MCP in full" was taken
through a custom base URL, where 2.1.303 turns tool search off; in `auto` against the stand-in,
whose token count is a guess, Claude Code deferred Trek's tools, so which of the two ADEMark would
have seen depends on its real count against the threshold.)

On today's CLI Trek's request is now below the bare CLI's: 3,314 o200k (22%) less than before,
about 4.3K Anthropic tokens. In ADEMark's terms (its Bare CLI's segments plus Trek's difference
from the bare TUI on 2.1.303 in the same state, built-in tools at 1.26, the notes at 1.43 and the
MCP text at 1.56), the first request is about 11.7K tokens against 20.2K for the Bare CLI, from
16.0K (deferred) or 32.7K (in full) before.

Not done:

- **One `trek-mcp` per session.** Still about 150 o200k of server prefixes and preambles and four
  processes (2.2 MB each) a session; the renaming it needs is unchanged from 2026-11-13.
- **`trek-viz` as a skill.** 424 o200k a request; moving the spec out would cost a read of the
  skill before every picture, and the agent might stop offering one unprompted.
- **`ListAgents`** (268): it lists what `SendMessage` reaches, Claude Code's own sub-agents and
  teammates among them, which Trek doesn't replace.

## 2026-12-03: computer use says it's the way to use apps

Orca (another agent app) leaves a `computer-use` skill in `~/.agents/skills` that sends every
agent to its `orca computer` CLI; agents Trek runs read that folder, so with Trek's computer use
on they could take Orca's route. Trek now says, only in sessions handed `trek-computer`
(Tools › Computer use, off by default; nothing is added to a default session):

| Where | Who reads it | Chars before → after |
| --- | --- | --- |
| trek-computer's instructions, first sentence (in front / background) | agents that pass server instructions on (Claude Code, Trek's own loop) | 805 → 892 / 1,241 → 1,328 |
| Codex's tool-search line, ending with `COMPUTER_USE_NOTE` | Codex (it hides server instructions) | 200 → 303 |
| `COMPUTER_USE_NOTE` after the first-message notes | OpenCode, ACP agents | 0 → 102 |

Budgets raised to the new size plus about 10%: computer 985, computer-background 1,460, the
tool-search line 335; Codex's notes with everything on are 4,037 chars (budget 4,150, was 4,000). Claude Code is also started with `skillOverrides: {"computer-use": "off"}`
for such a session (in `--settings`, so nothing of the user's changes): the skill isn't listed,
which costs nothing and takes a line out of its skill list.

## 2026-12-03: computer use answers with what changed

Background computer use was made to need fewer calls (crates/trek-mcp/README.md, "Fewer round
trips"): `open_app` answers with the window's elements, an action with what it changed, and
`press` takes a menu item's path. The instructions say so in place of "read again after the window
changes", and `press` has one more argument. In characters, as the budget test counts them:

| trek-computer (background) | Before | After |
| --- | ---: | ---: |
| Instructions | 1,328 | 1,450 |
| Tool schemas | 7,213 | 7,378 |

"Before" is with the sentence of the section above, which stays first; this adds 122 characters
after it. About +30 and +40 o200k tokens a request (not re-measured with the tokenizer: the
characters at this doc's ratio for the same text). The instructions' budget set above (1,460, for
1,328) would have left 10 characters, so it's raised to the new size plus about 10%: 1,595. The
tool schemas are inside their budget of 2026-11-09 (7,775), which stands, as does the total for
everything on (45,000). In front, and on Windows and Linux, nothing changed.
What it buys, measured with `computer-bench` on Claude Code (Sonnet 5.5, low effort): a turn that
opens an app, uses a menu, types in a field or fills a form makes 1, 2, 2 and 6 calls where it made
2, 4, 4 and 9.

## 2026-12-10: secrets by reference

Password managers (docs/SECRETS.md) give trek-orchestrate three
tools that are offered in every session, transcript-only ones included, as `request_secret` is:
`list_secrets`, `run_with_secrets` and `use_secret`. Their descriptions were cut to what an agent
needs to pick them (the card, the hosts and the grants are Trek's to explain, not the model's):
294, 785 and 445 characters as MCP JSON. The instructions gain one clause after
`request_secret`'s and lose three words elsewhere. In characters, as the budget test counts them:

| trek-orchestrate | Before | After |
| --- | ---: | ---: |
| Instructions | 836 | 918 |
| Tool schemas | 10,838 | 12,362 |
| Everything on | 44,456 | 46,062 |

About +400 o200k tokens a request for an agent that sends MCP schemas in full (not re-measured
with the tokenizer: the characters at this doc's ratio); Claude Code defers MCP tools, so for it
only the instructions' +82 characters count. The instructions stay inside their budget (920). The
tool schemas' budget is raised to the new size plus about 10%: 13,600. The total for everything on
goes to 47,500, a little headroom rather than 10%, so the next family to grow still has to look.

## 2026-12-10: Android

`trek-mcp android` is new: 13 tools (android_list, boot, shutdown, screenshot, elements, tap, wait,
swipe, type, key, install, launch, open_url) on every platform. Measured as `prompt_budget` measures
(characters): instructions 428, tool schemas 4,765, under the simulator's 6,670. A session is handed
it only where an Android SDK with adb is found (Trek's own install, Android Studio's, ANDROID_HOME or
adb on PATH) and Tools › Android tools is on, so a computer without one pays nothing. Its budget is
checked on every platform (`android_budget` in crates/trek-mcp/src/main.rs: 470 and 5,250), and
`ALL_CHARS` rose from 47,500 to 53,000 (51,255 measured with it).

## 2026-12-13: sign-ins by reference

trek-browser gains `browser_fill_secret` on a Mac, where the Browser can fill (19 tools; 18 on
Windows and Linux). Its first description said when the user is asked and what each field is for; the
schema's names say that already, so both were cut. In characters, as the budget test counts them:
tool schemas 7,355, instructions 630 (unchanged). The tool schemas' budget goes from 7,300 to 8,000,
about 10% over. trek-shop's 13 tools go only to a thread of a user who turned Shop on (Settings ›
Connections), so they aren't counted here.

## 2026-12-18: frames from other sites

trek-browser's tools read and act in a frame from another site (a sign-in box, a payment form) on
macOS and Windows. Four descriptions say so, in as few words as do it: `browser_snapshot` (the
frame sits under its line, which names its site, with refs like `f2e5`), `browser_wait`,
`browser_text` and `browser_fill_secret` (a login saved for the frame's own site). No tool is
added, and the per-tool `ref` description stays as it was: the snapshot's says what a frame's ref
looks like once. In characters, as the budget test counts them on a Mac: tool schemas 7,355 →
7,604 (+249), instructions 630 (unchanged), inside the budget of 8,000. Linux's snapshot says such
a frame is named, not read, and its wait and text don't say they read one.

## 2026-12-21: what list_threads answers

An answer costs as much as a description, once per call, and nothing held it to a size. A thread
that had started 200 others got 90,600 characters from `list_threads`, oldest first, so an agent
whose client shows only the start of a long answer saw threads that ended weeks ago. It also read
every one of their histories to answer. Now it lists what's working, waiting on the user, paused or
failed within a day, then the last three to finish, and counts the rest; `status`, `find` and
`limit` list them, `projects` the projects. Running sub-agents are in it too. Two hundred threads
with little going on stay under 2,500 characters (`a_lead_with_two_hundred_threads_sees_what_is_going_on`
in crates/trek-app/tests/lineage.rs), and no history is read.

Its options cost 639 characters of schema and description (orchestrate: 12,708 to 13,347, inside
its 13,600), which one call makes up for. `ALL_CHARS` goes from 53,000 to 54,500.

`list_models` answered with every model of every provider: 211,000 characters with a router among
them, whose catalog alone is hundreds long. Now an agent with more than 12 shows its first 12, its
default among them, and says how many `more` there are; `agent` lists up to 100 of one, and `find`
those with some words in their name. Asking for a model there isn't names the 12 most like it,
where it named them all. `delegate_task` and `start_thread` say how to pick an effort for the job
(184 characters each, 87 before). Orchestrate's schemas: 13,347 to 13,804, budget 14,500.

Every orchestrate tool now answers in one line of JSON: the spaces and line breaks were a fifth of
a long list.

## 2026-12-21: the notes ask for a finished picture

Asked for a chart, a newer model draws the plainest one that will do. One sentence in the `trek-viz`
note asks for better: the finding in the title, the type whose shape shows it, marks in order of
size, units, and a tone on only the mark or two that are the point. The note grew by 216 characters
(1,488 to 1,704; about 54 tokens a request), the limits a model never meets taken out to pay for some
of it. The same ten requests were answered before and after, and drawn. The budgets go to 3,500 and
3,950, and Codex's to 4,350. What a page needs to look finished is in the skill `trek-html`, which
costs nothing until it's read.

## 2026-12-31: a board for the agents of one job

Off by default, and nothing goes out while it's off. With Settings › Tools › Team board on,
`team_post` and `team_read` add 1,321 characters of schema to orchestrate's (14,044 to 15,365,
budget 16,300, `orchestrate-team`), and one note of 378 characters goes with the others
(`trek_core::team::AGENT_NOTE`): about 420 tokens a request together, for every thread whose
agent has those tools (no bot, no Google agent on a personal plan), cached after the first. The note
is the same for a lead, its workers and a thread that never has one, so that no session starts anew
for it.

What costs more is the news itself. A message has up to 8 posts, each of 600 characters and 1,000 of
paths at most (a usual one is under 200 together), goes only into the turn of an agent it matters
to, and at most 40 times a job; it stays in that agent's context like anything it read. Each post is
a tool call of its own, so a request with the agent's whole context.

## The budget tests

- `crates/trek-app/src/workspace/prompt_budget.rs` builds the notes with `agent_notes`, the function
  `session_notes` uses, for default settings and with a verification skill, and asserts their size
  (3,500 and 3,950 chars today; 3,250 and 3,700 were set on 2026-11-13, when the notes were 2,997 and 3,441 with the Trek themes
  sentence, about 8% under each; on 2026-11-26, measured with `TREK_PROMPT_DUMP`, 3,249 and
  3,697: one and three characters of headroom, so the next sentence added needs one taken out
  or a new budget), that the wrapper stays small,
  and that each piece goes in once. It also builds Codex's first-message notes with
  `trek_agents::message_notes`: the tool-search line is held to 335 chars (220 until 2026-12-03) and
  Codex's notes with everything on to 4,350 (4,000 until 2026-12-03; 3,944 on 2026-11-26).
- `crates/trek-mcp/src/main.rs`, `prompt_budget`: each family's server instructions and tool schemas,
  as `initialize` and `tools/list` return them, against a per-family budget, and all of them
  together (54,500 chars today). Since
  2026-11-14 also the iPhone's family before a phone is connected (`phone-setup`: 300 and 700
  chars, 232 and 451 today). The tables above are as measured on their days: by 2026-11-26
  trek-orchestrate had 14 tools (the transcript pair and `request_secret` came after) and
  everything on a Mac was 76.
- `trek_agents::claude`: `the_tools_trek_replaces_are_left_out_unless_the_setting_keeps_them` and
  `tool_search_is_forced_only_for_anthropics_own_api` hold the command line and the environment.
- `trek_core::visualization`'s and `trek_core::artifact`'s own compactness tests now stop at 1,750
  and 500 chars (the first at 1,600 until 2026-12-21); `artifact`'s checks the skill keeps every rule the note used to carry.

The `trek-html` note grew by 8 characters on 2026-11-26 (453 to 461): it now says "(only cdnjs
loads unasked)", since a page loads from other hosts only once the user allows them on its card,
and an agent that doesn't know writes pages that open with a question. The words came out of the
same note ("built-in", "and", "follow"); what loads without asking, and what asks, is in full in
the `trek-html` skill, which costs nothing until an agent writes a page.

To raise a budget on purpose: re-measure as above, update the tables here, and set the constant to
the new size plus about 10%. Every character goes out with every request of every thread, so look
for words to cut first, and say a thing once: in the tool description or the server instructions,
not both.
