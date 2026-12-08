# Agents, models, and permissions

## What it does

Detects installed CLI/ACP agents, exposes subscription and usage information, and supports direct API and local-model providers. Each thread chooses model/effort and one of four hand-holding levels. Settings control default agent behavior and permission policy; API keys live in the macOS Keychain. An Anthropic organization key also stores a workspace ID (`wrkspc_…`, Settings → API Keys, or `ANTHROPIC_WORKSPACE_ID`); without it Anthropic refuses the key and Trek says it needs a workspace, not that the key is invalid. At **Full access** nothing waits on the user for an approval: what an agent still asks to do (Claude Code asks about some paths even with its checks bypassed) is allowed as it arrives, with no alert and no Needs-you, for a sub-agent working for such a thread too. Questions, plans and secrets still need the user, and so do the Browser's own asks and whatever a permission rule says to ask about every time (`Workspace::apply_agent_events`; test `full_access_allows_what_an_agent_still_asks` in `tests/orchestrate.rs`).

Permission rules sit on top of the levels: a short list in **Settings → Permissions**, each a command, file edit, web fetch or tool pattern plus allow, ask or deny. Deny wins, then ask, then allow; a deny holds at Full access. Command rules read a line the way a shell would (`trek_core::permission_rules`), and anything they can't read counts as matching a deny and never as matching an allow. The same page has a tester (which rule decides, and what happens at each level) and says where rules reach. They're enforced where Trek answers for an agent: Direct's `permitted`, a `PreToolUse` hook on Claude Code's control channel (every mode, `bypassPermissions` included), Codex's approvals (at Full access, its `untrusted` policy while a deny or ask rule exists, so each command checks with Trek; below that, only what asks to leave the sandbox, since an approval under `untrusted` lifts the sandbox for that command: a command inside it runs first, and Trek notes it and stops the turn for a deny), and ACP's permission prompts (only what the agent asks about). `crates/trek-agents/tests/rules_live.rs` checks this against the real CLIs and a local stand-in model.

An approval card's **Allow for session** remembers for the session; **Always allow…** writes a rule, editable first, that Settings lists. Where a rule says to ask every time, no card offers Allow for session (the Mac's, the editor's, the phone's, which hears the rule as `asked_by`), and `respond` turns one into Allow. While an approval or a mid-turn plan waits, sending from the composer (or the phone, or the side bar's ⌘↩) declines it and sends the words as the reason, whatever the queue-or-steer default; the composer's placeholder says so, and the queue key (`⌥↩` when steering is the default) leaves the card up instead. A question still takes typed words as its answer; diff comments wait for it (a toast says so).

An agent asks for a token with `request_secret` on `trek-orchestrate`: a masked card with the name and why. The value goes to a private file under `session-secrets/` in the data folder (0600, removed on quit, on the thread's deletion and at the next launch) and the agent gets only the path. It never goes into the transcript, the store, the logs or the phone, which sees only a note to answer on the computer (and is refused any message, queue edit or plan feedback while the card is up, and the file itself); a message typed while the card is up goes back to the composer it was typed in (a thread window's, the side bar's), a switch of agent waits, and nothing typed meanwhile is kept with the unsent messages. Once given, the value is taken out of every message from anywhere (another agent's brief, a new thread's title) and of what's kept unsent. If the agent prints the value, Trek takes it out of what it shows and stores (`scrub_event`), but can't reach the agent's own history. Direct sessions don't have the tool.

Claude Code and Codex can have several accounts: a label and a config folder of its own under Trek's data folder (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`), linked to the user's own setup. The default account is the user's normal login, no variable set. A thread runs on the account picked in the model menu; moving it starts a new session there from a recap, so in a thread under way the pick waits for the next message as a switch of agent does (the bar names the account), and with a switch waiting the menu lists the new agent's accounts. A thread started from the phone runs on the agent's normal login. The Usage card has a row per account, and a limit bar offers "Continue on <account>". Grok can too (`GROK_HOME`, default `~/.grok`); plan usage comes from `grok usage` or the `/usage` panel and shows on the Usage card and in the footer while a Grok model is in use; another Grok login is added the same way.

Agents added from the ACP Registry are kept up to date by the same check as the CLIs (`agent_update::check_all` → `check_registry`/`registry_rows`, rows `registry:<id>`): the registry's index is fetched, a newer version (never an older one; numbers compare, `registry::newer_listed`) is offered in Settings' updates card, the sidebar card and Update all, and Trek installs it itself (`Builtin::Registry` → `registry::update`): beside the version in use, SHA-256 checked, started once to answer ACP's `initialize`, then handed over through a receipt (`agents/<id>/<version>/.trek-install.json`); one that doesn't start is removed and the old version stays. Old versions go once no session runs them (`registry::prune`). After any ACP agent's update, and after a login terminal, what it reported (its models) is asked again (`forget_acp_info`, `acp_probe_fresh`). The summary under "Check for agent updates" says "up to date" only of agents it compared, and names those it doesn't check (your own command, a CLI it can't place, a registry agent added since the last check). Google's Antigravity CLI (`agy acp`) is built in as "Antigravity CLI"; the registry's "Google Antigravity" is Google's separate ACP server with fewer models, and its row says so when the CLI is installed.

An idle thread gives its agent's memory back (`crates/trek-app/src/idle_sessions.rs`): once its session has been quiet for `IDLE_SESSION` (90 s) with nothing waiting on the process — no turn, no background shell or monitor, none of the agent's own sub-agents or Trek's at work for it, no question or approval, no held message — `Workspace::reap_idle_sessions` (every 10 s) ends the CLI, on screen or not. Its next message, or typing one in its composer (`warm_thread`), starts it again on the same session (Claude Code `--resume`, Codex `thread/resume`, ACP `session/load`), with a recap only as the agent's fallback; the transcript, model, effort and access stay, and what the session says as it starts (an MCP server left out) isn't shown twice. An ACP agent without `session/load`, and Direct, keep their sessions (`trek_agents::Reopens`). The log says `idle session of thread <id> ended`; `perf sessions` (shots harness) lists the threads with a live session.

Direct (API-key and local-model) sessions don't give up on an answer with nothing in it (`crates/trek-agents/src/direct.rs`, `EmptyLadder`). An answer with no words and no call is asked again: once as it was when it wasn't cut off; with the model's whole known output limit when its reasoning filled the limit; then one step less effort for that request (the nearest one the model tells apart, `lower_effort`: DeepSeek V4 Flash goes from high straight to reasoning off); then once more with a nudge to answer. A rung that can't change anything is passed over, each one that adapts shows a note in the transcript, and only when all have failed does the answer stop, saying what was tried. When OpenRouter's credit is what caps the output ("can only afford N"), more room is skipped and the stop says to add credit. Tests: `reasoning_that_fills_the_limit_gets_more_room_then_less_effort`, `the_last_rung_nudges_and_only_then_the_answer_stops`, `output_capped_by_credit_goes_straight_to_less_effort_and_says_why`.

## Reach it as a user

Open **Settings → Agents & Subscriptions**, **API Keys**, **Local Models**, **General**, or **Permissions**. Thread-specific choices live below the composer.

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev open settings:agents-&-subscriptions
./.agents/skills/verify-trek/scripts/trek-dev screenshot agents
./.agents/skills/verify-trek/scripts/trek-dev open settings:permissions
./.agents/skills/verify-trek/scripts/trek-dev send "permission"   # the mock asks to run a command: card, "Always allow…", and a typed reply
./.agents/skills/verify-trek/scripts/trek-dev control secret-demo   # a secret's request card on the thread on screen
./.agents/skills/verify-trek/scripts/trek-dev control accounts-demo   # usage-demo, with a second account per agent
./.agents/skills/verify-trek/scripts/trek-dev control models-demo   # long model lists as real agents name them: an OpenCode-style "Abliteration" (Google/…, abliteration.ai/…), OpenRouter (Google: …), Ollama, Claude Code, Codex; the model panel groups them by provider and cuts long names in the middle
./.agents/skills/verify-trek/scripts/trek-dev control google-agents-demo   # Antigravity CLI (4 models), the registry's Google Antigravity (added, 3) and Gemini CLI, signed in: Settings › Agents shows one Antigravity row; `google-agents-demo registry-only` drops the CLI, so the registry one is the row
./.agents/skills/verify-trek/scripts/trek-dev control media-demo install ffmpeg   # a real download into the run's data folder, with progress in Settings › Tools › Video (media-demo failed yt-dlp: the failed row)
./.agents/skills/verify-trek/scripts/trek-dev control sign-in-demo start   # Droid signed out; its login opened in the terminal dock (no program runs)
./.agents/skills/verify-trek/scripts/trek-dev control sign-in-demo done    # what Trek's next look at Droid would find: signed in. Within seconds: a toast, the dock strip, Settings' row
```

A registry agent's update end to end, with no network and no agent of yours: `TREK_ACP_REGISTRY` points the app at a fixture registry, whose binaries are read from an `archives` folder beside it (checksums still checked) and which an isolated app may install, check and probe.

```sh
python3 -I evidence/registry-fixture/make.py 1.0.0   # a stand-in ACP agent: 1.0.0 with 3 models, 1.1.0 with 6
TREK_ACP_REGISTRY="$PWD/evidence/registry-fixture/registry.json" ./.agents/skills/verify-trek/scripts/trek-dev start
./.agents/skills/verify-trek/scripts/trek-dev open settings:agents-&-subscriptions
./.agents/skills/verify-trek/scripts/trek-dev control click add-agent
./.agents/skills/verify-trek/scripts/trek-dev control click registry-add-stand-in-agent   # Signed in · 3 models · v1.0.0
python3 -I evidence/registry-fixture/make.py 1.1.0                                          # the registry now lists 1.1.0
./.agents/skills/verify-trek/scripts/trek-dev control click check-agent-updates             # 1.0.0 → 1.1.0, Update
./.agents/skills/verify-trek/scripts/trek-dev control click agent-update-registry:stand-in-agent   # 6 models · v1.1.0
```

The isolated app exposes only the Mock agent and never reads the Keychain. Test real-agent detection manually in a normal profile; do not put credentials into verification commands or files.

For a recording that needs the agents installed on this Mac side by side, `trek-dev start --real-agents` sets `TREK_REAL_AGENTS=1`, and the `shots` build then calls `paths::allow_real_agents`: detection, ACP probes, Codex's and the API providers' model lists, key checks and sessions run as in the user's own Trek (`paths::real_agents`), with no mock. Warning: turns use the owner's real accounts and agent histories and cost what they cost, and `start`/`status` say `real agents: on, turns will use your accounts`; the data folder, the in-memory Keychain, imports off, notifications off and the signed-out `gh` stay as they are.

## Code

`crates/trek-app/src/settings_view/pages.rs`, `composer.rs`, `workspace.rs`; rules and requests: `crates/trek-core/src/permission_rules.rs`, `session_secrets.rs`, `crates/trek-agents/src/rules.rs`, `crates/trek-app/src/settings_view/rules.rs`, `workspace/permission_requests.rs`, `thread_view/permission_cards.rs`; detection/catalog/settings in `crates/trek-core/src/`; sessions in `crates/trek-agents/src/`. Accounts: `crates/trek-core/src/accounts.rs`, `crates/trek-app/src/workspace/accounts.rs`, `crates/trek-app/src/settings_view/accounts.rs`.

## Verify

Detection status and model lists are accurate, unsupported combinations are unavailable, changed defaults affect only new drafts, and permission escalation requires the designed user acknowledgement.

