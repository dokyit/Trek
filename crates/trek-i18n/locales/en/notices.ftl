## The user's permission rules

# $action is Allow, Ask or Deny. It goes into `notice-rule-stopped` and
# `notice-rule-stopped-unsure`.
notice-rule-command = { $action } command `{ $pattern }`
notice-rule-edit = { $action } file edit `{ $pattern }`
notice-rule-fetch = { $action } web fetch `{ $pattern }`
notice-rule-tool = { $action } tool `{ $pattern }`
notice-rule-own-files = Trek's own rule: no bot changes what Trek has of your bots and phones
notice-rule-own-pages = Trek's own rule: a bot that looks for jobs reads pages through Trek
notice-rule-own-push = Trek's own rule: a bot changes your GitHub profile only with Trek's tool
notice-rule-own-keychain = Trek's own rule: no reading Trek's Keychain items
notice-rule-own-apps = Trek's own rule: no command of a bot's uses your messages, contacts, calendar or reminders
notice-rule-stopped = Your rule stopped `{ $what }` ({ $rule }).
notice-rule-stopped-own-files = Trek stopped a change to `{ $what }`: bots don't change what Trek has of your bots and phones.
notice-rule-stopped-push = Trek stopped `{ $what }`: this bot changes your GitHub profile only with the tool that asks you.
notice-rule-stopped-pages = Trek stopped `{ $what }`: this bot reads pages through Trek.
notice-rule-stopped-own-apps = Trek stopped `{ $what }`: a bot's commands don't use your messages, contacts, calendar or reminders.
notice-rule-stopped-keychain = Trek stopped `{ $what }`: agents don't read Trek's own Keychain items.
notice-rule-stopped-long = Trek stopped `{ $what }`: it's too long or too involved for Trek to check whole.
notice-rule-stopped-unsure = Trek stopped `{ $what }`: it's too long or too involved to check against your rule ({ $rule }).

## A turn cut off, and what Trek does about one that failed

notice-interrupted = Interrupted
notice-interrupted-by-quit = Interrupted: Trek closed before this turn finished
notice-offline = Trek carries on when the connection is back.
notice-restarted = Trek restarted { $agent } to carry on.
notice-asked-to-carry-on = Trek asked it to carry on.
error-gave-up = Trek kept trying and gave up; send a message to try again.
error-disk-full = The disk is full, so the agent couldn't start its tools. Free some space, then send again.
error-too-many-files = Trek has too many files open, so the agent couldn't start. Stop some agents, or quit Trek and open it again, then send again.
error-provider-refused = The provider refused the request: { $message }
error-provider-refused-status = The provider refused the request ({ $status }): { $message }
error-other-model = Pick another model for this thread, or sign the agent in with an account that has it.

## An agent that can't start

error-not-installed = { $agent } isn't installed. Install it in Settings › { settings-page-agents }.
error-not-installed-command = { $agent } isn't installed. Install it in Settings › { settings-page-agents }, or run: { $command }
error-not-installed-hint = { $agent } isn't installed ({ $command })
error-unknown-agent = Unknown ACP agent: { $agent }
# $why is one of the messages below, down to `error-batch-space`.
error-cant-start = { $agent } can't start: { $why }
error-needs-node = npx isn't on your PATH: install Node.js to run it.
error-needs-uv = uvx isn't on your PATH: install uv to run it.
error-download-gone = Its download is gone. Remove it and add it again from the ACP Registry.
error-no-such-file = { $path } doesn't exist.
error-not-on-path = { $command } isn't on your PATH.
error-batch-line-break = { $script } is a batch script, which Windows runs through cmd.exe, and cmd.exe can't be given an argument with a line break in it (argument { $argument } has one).
error-batch-too-long = { $script } is a batch script, which Windows runs through cmd.exe, and its command line would be { $length } characters, over cmd.exe's limit of { $limit }.
error-batch-name = { $script } is a batch script, which the agent can only start through cmd.exe, and cmd.exe would act on a character in its name (one of & | < > ^ % or a quote).
error-batch-argument = { $script } is a batch script, which the agent can only start through cmd.exe, and cmd.exe would act on a character in argument { $argument } (one of & | < > ^ % or a quote).
error-batch-space = { $script } is a batch script in a folder with a space in its name, which can't be handed through cmd.exe; use its name (it's on your PATH) instead.
error-start-failed = failed to start { $program }: { $why }
error-session-crashed = the agent session crashed: { $why }
error-agent-exited = { $agent } exited: { $why }
error-agent-exited-silently = { $agent } exited unexpectedly
error-no-answer = { $agent } didn't answer { $method } in { $seconds }s
# $how is the agent's own words, or `error-sign-in-from-cli`.
error-needs-sign-in = { $agent } needs you to sign in first: { $how }
error-sign-in-from-cli = sign in from its CLI

## An agent's session: what it's given and what it goes on from

notice-server-left-out = MCP server { $server } wasn't started: { $why }
notice-remote-servers-left-out = { $agent } can't connect to remote MCP servers, so this session runs without { $servers }. Claude Code and Codex can use { $count ->
    [one] it
   *[other] them
}.
notice-lost-session = { $agent } couldn't reopen this conversation, so it continues in a new session without the earlier context.
notice-lost-session-recap = { $agent } couldn't reopen this conversation, so it continues in a new session with a recap of it.
notice-project-config-off = This project's own Claude Code setup (hooks, servers, skills or settings) is off until you allow it: in Trek on the computer it's on, over the message box or in Settings › Project. This folder's CLAUDE.md is still read.
notice-project-config-changed = This project's Claude Code setup changed. The new one stays out of this thread until you allow it.
notice-project-config-unchecked = Trek can't check all of this project's own Claude Code setup (hooks, servers, skills or settings), so all of it stays off. This folder's CLAUDE.md is still read.
notice-project-config-changed-unchecked = This project's Claude Code setup changed, and Trek can't check all of it. All of it stays out of this thread.
notice-project-local-off = What's new in this project's local Claude Code settings is off until you allow it: in Trek on the computer it's on, over the message box or in Settings › Project. The rest of its setup is on.
notice-project-local-changed = This project's local Claude Code settings changed. What's new in them stays out of this thread until you allow it.
notice-project-local-unchecked = Trek can't check all of this project's local Claude Code settings, so what it can't check stays off. The rest of its setup is on.
notice-project-local-changed-unchecked = This project's local Claude Code settings changed, and Trek can't check all of them. What it can't check stays out of this thread.
notice-claude-not-cut-back = Claude Code couldn't take its session back to that point, so it continues in a new session with a recap of this conversation.
notice-codex-reads-anywhere = Codex can't be kept to the project's files here, so its commands may read others without asking. A newer Codex may change that.
notice-codex-not-cut-back = Codex couldn't take its thread back to that point, so it continues in a new thread with a recap of this conversation.
notice-image-left-out = Image left out: { $why }
error-image-type = unsupported image type .{ $type } ({ $path })
error-image-unread = can't read image { $path }: { $why }
error-image-unseen = { $path }: this model can't see images
notice-model-refused = { $agent } didn't switch to { $model }: { $why }.
notice-model-now = This session is on { $model }.
error-plan-not-entered = { $agent } didn't switch to plan mode, so it could change files. Turn plan mode off to send this.
error-plan-not-entered-read-only = { $agent } didn't switch to plan mode, so it could change files, and this task is read-only. Ask another agent for advice.
error-plan-missing = { $agent } has no plan mode, so it could change files. Turn plan mode off to send this.
error-plan-missing-read-only = { $agent } has no plan mode, so it could change files, and this task is read-only. Ask another agent for advice.

## A turn, whoever runs it

error-turn-failed = The turn failed.
error-refused-to-continue = The agent refused to continue.
error-output-limit = The agent hit its output limit.
error-request-limit = The agent hit its request limit for this turn.
error-empty-turn = { $agent } ended the turn without a reply. Check that { $agent } is signed in and can answer when run in a terminal.
error-empty-turn-opencode = { $agent } ended the turn without a reply. Check that its provider is signed in: `{ $command }` in a terminal should answer.
error-empty-turn-free = { $agent } ended the turn without a reply. { $model } is a free model: it can be busy, reach a limit or be taken away.
error-free-limit = OpenCode's free usage limit is reached.
error-free-limit-wait = OpenCode's free usage limit is reached. It says to try again in { $minutes } min.
error-free-model-gone = OpenCode doesn't offer { $model } any more, so your message wasn't sent. Trek won't use another model unless you pick it.
error-no-model-to-start-on = OpenCode has none of the models Trek starts on by itself right now, so your message wasn't sent. Choose a model for this thread, then send it again.
error-free-model-refused = OpenCode didn't switch to { $model } ({ $why }), so your message wasn't sent. Trek won't use another model unless you pick it.
notice-sent-again = Trek sent your message again: { $agent } cancelled it with the step, and may have seen it once already.
notice-message-not-taken = A message sent during the turn wasn't taken: { $why }
# The last two of a list.
notice-and = { $first } and { $last }

## Claude Code

notice-claude-not-taken = Claude Code didn't take up { $messages }. Send it again.
notice-claude-task-not-stopped = Claude Code couldn't stop the background task: { $why }
notice-claude-change-refused = Claude Code didn't apply the change: { $why }
error-claude-no-reason = it didn't say why
error-claude-rejected = Claude Code rejected the change.
# { $model }: a model's name, "Opus 5". The row has Retry with another model under it.
error-claude-model = Claude Code can't run { $model } on your account. It may have been retired, or your plan may not include it. Your message is still here: retry it with another model.

## Codex

error-codex-not-sent = Not sent to Codex: { $messages }
notice-codex-unread = Stopped before Codex read this: { $messages }
notice-codex-sub-agent-finished = The sub-agent had finished before your message reached it.
notice-codex-command-no-terminal = Codex couldn't stop the background command: it had no terminal running it
notice-codex-command-not-stopped = Codex couldn't stop the background command: { $why }
notice-codex-sub-agent-not-stopped = Codex couldn't stop its sub-agent: { $why }
notice-codex-sub-agent-not-told = Codex couldn't pass your message to its sub-agent: { $why }
# $rule is `notice-rule-yours` or one of Trek's own, `notice-rule-own-…`.
notice-codex-ran = Codex ran `{ $command }` inside its sandbox without asking, so { $rule } couldn't ask first.
notice-codex-ran-stopped = Codex ran `{ $command }` inside its sandbox without asking, so { $rule } couldn't stop it. Trek stopped the turn.
notice-rule-yours = your rule ({ $rule })
notice-codex-sandbox-setup = Codex's Windows sandbox needs its one-time setup, so its commands fail before they start. Run codex once in a terminal and accept the sandbox setup it asks for (Set up in Terminal does it in Trek's), or set this thread's access to Full access.
notice-codex-set-up = Set up in Terminal

## OpenCode's two versions on one history

notice-opencode-shared = OpenCode 1.x and 2 now keep their sessions in one opencode.db: Trek added 1.x's tables to the one OpenCode 2 made, so 1.x opens it again, in a terminal too. A copy from before is at { $path }.
notice-opencode-moved-in = { $count ->
    [one] The session
   *[other] The { $count } sessions
} 1.x kept in opencode-1x.db moved in.
notice-opencode-merged = { $count ->
    [one] The session
   *[other] The { $count } sessions
} OpenCode 1.x kept in opencode-1x.db moved into opencode.db. A copy of opencode.db from before is at { $path }.
notice-opencode-refused = OpenCode 1.x keeps its sessions in opencode-1x.db: Trek couldn't add 1.x's tables to the opencode.db OpenCode 2 made ({ $why }). Trek shows both; in a terminal, 1.x needs OPENCODE_DB=opencode-1x.db.
error-opencode-made-by-2 = OpenCode 1.x can't open the history OpenCode 2 started ("{ $error }"). Use OpenCode 2, or point OPENCODE_DB at a database of 1.x's own; without OPENCODE_DB set, Trek makes opencode.db one both open.

## Models Trek runs itself: keys and the provider's answers

error-key-locked = Your saved { $provider } key is locked: an earlier copy of Trek saved it, and macOS only lets that copy read it. Open Settings → { settings-page-models } to allow access or paste it again.
error-no-key = No API key for { $provider }. Add one in Settings → { settings-page-models }.
error-no-model = Pick a model first
error-key-refused = Check the key in Settings → { settings-page-models }, or paste a new one there if it was revoked.
error-unreachable-host = Couldn't reach { $host }. Check the internet connection
error-unreachable = Couldn't reach the provider: { $why }
error-server-down = Nothing is answering at { $address }. Is the server running?
error-headers-timeout = Timed out waiting for response headers after { $seconds } seconds
error-connection-dropped = The connection dropped while the answer was coming: { $why }
error-connection-closed = The connection closed before the answer finished
error-provider-silent = The provider sent nothing for { $seconds } seconds
error-provider-reported = The provider reported an error
error-content-filter = The provider's content filter stopped this answer.
# $about is Anthropic's name for the rule that stopped it, or nothing.
error-declined = Claude's safety check stopped this answer{ $about ->
    [cyber] , under its rules on cybersecurity
    [cryptanalysis] , under its rules on breaking cryptography
    [bio] , under its rules on biology
    [frontier_llm] , under its rules on building large AI models
   *[other] {""}
}. It can stop harmless requests too: say it another way, or pick another model.
error-declined-reasoning = Claude's safety check stopped this answer: it read the request as asking for the model's private reasoning word for word. Ask for a short explanation instead.
error-answer-unfit = The model's answer didn't fit the form it was asked for
error-declined-again = It stopped the answer before this one too. The work done for that one is still in the conversation, so the next answer may be stopped as well. Another model can carry on from it.
notice-declined-asked-again = Claude's safety check stopped this answer too, so it's asked again without the message it stopped before. That message is out of the conversation from here on.
# $from and $to are models' names, or `notice-another-model`.
notice-model-fell-back = { $from }'s safety check stopped its answer, so { $to } is answering instead.
notice-another-model = another model
notice-trying-again = { $error }. Trying again in { $seconds } seconds (attempt { $attempt } of { $attempts }).
notice-no-tools = This model can't use tools, so it can only answer in words.
notice-no-tools-vllm = This server isn't set up for tools, so this model can only answer in words. For vLLM, start it with --enable-auto-tool-choice and --tool-call-parser.
notice-no-tools-llama = This server isn't set up for tools, so this model can only answer in words. For llama.cpp, start it with --jinja.

## Models Trek runs itself: how an answer goes

notice-nothing-to-compact = Nothing to compact yet: send a message first.
error-compact-failed = Couldn't compact: { $why }. The conversation is as it was.
error-no-notes = the model wrote no notes
error-notes-cut = the model's notes were cut off
error-context-too-full = the context is too full to summarize
# $why is one of the two below.
notice-fresh-context = { $why }, so this answer goes on in a fresh one.
notice-fresh-context-searchable = { $why }, so this answer goes on in a fresh one: the earlier conversation stays searchable in the transcript.
notice-context-refused = The provider refused the conversation as it stood
notice-context-full = The context was { $percent }% full
notice-max-rounds = Stopped at { $rounds } tool-call rounds in one answer. Send a message and it picks up where it left off.
notice-stuck = Stopped: the model kept making the same calls and getting the same results.
error-keeps-hitting-limit = The model keeps hitting its output limit, so the answer stopped here.
notice-asked-to-check = The model said it was done, but { $files }, so it was asked to check.
notice-file-empty = { $path } is empty
notice-file-missing = { $path } isn't there yet
notice-empty-more-room = The model spent its { $sent } output tokens on reasoning and wrote nothing, so it's asked again with room for { $raised }.
# $effort is `notice-effort`.
notice-empty-less-effort = The model wrote nothing, so it's asked again with { $effort } for this request.
notice-empty-nudge = The model wrote nothing again, so it's asked once more and told to answer.
notice-effort = { $effort ->
    [off] reasoning off
    [xhigh] extra high effort
   *[other] { $effort } effort
}
# $tried is `notice-even-with`, or nothing.
error-empty-no-credit = The model spent all the output your { $provider } credit covers ({ $tokens } tokens) on reasoning and wrote nothing{ $tried }. Add credit, or pick a lower effort.
error-empty-output-limit = The model used its whole output limit on reasoning and wrote nothing{ $tried }. Try a lower effort or another model.
error-empty = The model returned an empty answer{ $tried }.
# $tried lists `notice-effort` and the two below.
notice-even-with = , even with { $tried }
notice-tried-room = more room to answer
notice-tried-nudge = a nudge to answer

## A thread: its folder, its session and what it leaves running

notice-stopped = Stopped
notice-private-answer = Private answer sent
notice-handed-over = Handed over from { $from } to { $to }
notice-task-stopped = { $task } stopped with the session
notice-tasks-stopped = { $count } background tasks stopped with the session
notice-orphans-ended = Work left running in the background stopped when Trek closed
notice-stopped-waiting = Stopped waiting for the connection. Send a message to carry on.
notice-recap = { $agent } can't take its own session back to this point, so your next message starts a new session with a recap of the conversation so far.
notice-worktree-left = Runs in the project folder now. The agent starts a new session there; this transcript stays.
notice-worktree-removed = Its worktree was removed. The thread runs in the project folder now, in a new agent session.
# $files are the names of up to three, $more how many there are besides, $count how many in all.
notice-worktree-left-out = { $files }{ $more ->
    [0] {""}
   *[other] {" "}and { $more } more
} { $count ->
    [one] wasn't copied into the worktree: it leads outside the project or is a link to a folder.
   *[other] weren't copied into the worktree: they lead outside the project or are links to a folder.
}
notice-ci-still-failing = CI is still failing after { $tries } tries. Trek won't send it again by itself.
# The end of a notice from another computer ($machine) with an older Trek.
notice-machine-too-old = { $machine } needs Trek { $version } or later to take it from here.
error-agent-stopped = The agent stopped unexpectedly.
error-folder-gone = The folder this thread works in isn't there any more: { $folder }. If it was moved or renamed, put it back and send again, or start a new thread in the folder where it is now.
error-thread-not-loaded = Couldn't load this thread: { $why }
error-thread-not-opened = Couldn't open this thread: { $why }
error-worktree-not-created = Couldn't create the worktree: { $why }
error-sign-in-again = Sign in to { $agent } again in Settings › { settings-page-agents }.

## Reports kept for a thread until the user's next message (`PARKED_UNTIL` is how each ends)

notice-parked-threads = News of threads it started is kept for this thread: { $agent } hears it once your next message here is answered.
notice-threads-woke = News of its threads has woken { $agent } { $count } times since your last message.
notice-parked-call = What came of a call that waited for you is kept for this thread: { $agent } hears it once your next message here is answered.
notice-parked-reports = { $count } reports are kept for this thread: { $agent } hears them once your next message here is answered.
notice-parked-sub-agents = { $count ->
    [one] A sub-agent's report is kept for this thread: { $agent } hears it
   *[other] { $count } sub-agents' reports are kept for this thread: { $agent } hears them
} once your next message here is answered.

## Usage limits

limit-session = 5-hour limit
limit-weekly = Weekly limit
limit-model = { $model } limit
limit-other = Usage limit
# $limit is one of the four above.
notice-wrap-up = { $limit } { $percent }% used: asked the agent to wrap up
# $at is `time-clock`, `time-tomorrow` or `time-date`.
notice-wrap-up-resets = { $limit } { $percent }% used (resets { $at }): asked the agent to wrap up
limit-daily = Daily limit
limit-monthly = Monthly limit
# A window for one model or surface alone, its $name.
limit-window-of = { $window ->
    [session] 5-hour
    [daily] Daily
    [monthly] Monthly
   *[weekly] Weekly
} · { $name }

## What an MCP server asked the user

# Followed by ": " and what came of it: a choice's own words or one of the three below.
notice-server-asked = { $server } asked before “{ $tool }”
notice-server-answered = answered
notice-server-unanswered = not answered
notice-server-unanswered-undone = not answered, nothing done

## Secrets and purchases

notice-secret-saved = { $name } saved for this session. The agent has its file's path, not the value.
# $how is what allowed it: one of the messages below, down to `secret-grant`.
notice-secret-used = Used { $secrets } · { $how }
notice-secret-not-used = Couldn't use { $secrets }
notice-secret-filled = Filled { $secrets } at { $site } · { $how }
notice-secret-not-filled = Couldn't fill { $secrets }
secret-once = allowed once
secret-once-bot-removed = allowed once (the bot was removed)
secret-once-no-project = allowed once (this thread has no project to grant it in)
secret-once-each-time = allowed once (Trek asks each time here)
secret-once-not-public = allowed once (Trek asks each time on a page that isn't a public https site)
secret-once-not-granted = allowed once (the grant couldn't be made)
# $length is `secret-an-hour`, `secret-until-quit` or `secret-always`.
secret-allowed-bot = allowed for { $bot } { $length }
secret-allowed-project = allowed in this project { $length }
secret-grant = grant { $pattern } ({ $length })
secret-an-hour = for an hour
secret-until-quit = until Trek quits
secret-always = always
# These follow `secret-allowed-…` after a comma.
secret-this-command = for this command alone
secret-to-hosts = to { $hosts }
secret-to-no-host = to no host a command names
notice-purchase-approved = Purchase approved in Trek. Approve it in the Link app too.
notice-purchase-approved-link = Purchase approved in Trek. Approve it in Link too: { $url }

## Trek's own commands: /permissions, /usage, /context, /cost, /model

# $level is `palette-supervised`, `palette-edits`, `palette-auto` or `palette-full`.
notice-level = Hand-holding is **{ $level }**. Switch with `/permissions supervised`, `/permissions edits`, `/permissions auto` or `/permissions full`.
notice-level-unknown = Unknown level “{ $level }”. Use supervised, edits, auto or full.
# $means is one of the four below.
notice-level-set = Hand-holding set to **{ $level }**. { $means }
level-supervised = Asks before every edit and command.
level-edits = Applies file edits automatically. Asks before running commands.
level-auto = Works on its own. Checks with you before risky actions.
level-full = No prompts and no sandbox. Only for trusted work.
error-full-access-off = Full access is off. Turn on “Allow Full access” in Settings → Permissions first.
error-bot-level = This is { $bot }'s thread: it runs at the bot's own level ({ $level }). Change it in the bot's settings › Access.
notice-usage-unknown = { $agent } hasn't reported its usage yet.
notice-no-plan = no plan reported
notice-usage-limit = { $limit }: { $percent }% used
# $at is one of the messages of `time-under-a-minute` and on.
notice-usage-limit-resets = { $limit }: { $percent }% used, resets { $at }
notice-context = { $used } of { $window } tokens in context ({ $percent }%).
notice-context-empty = Nothing is in context yet: this thread hasn't started.
notice-default-model = default model
notice-cost-unstarted = Nothing is spent yet: this thread hasn't started.
notice-cost-local = This session runs on a local model, so nothing is billed.
notice-cost-unused = Nothing used yet: the agent hasn't reported any tokens in this thread.
# $plan is `cost-plan` or `cost-subscription`.
notice-cost-unused-plan = Nothing used yet. This thread is included in { $plan }.

## What a thread cost: `/cost` and the tooltip of the estimate under the composer

cost-plan = your { $plan } plan
cost-subscription = your subscription
cost-included = Included in { $plan }
cost-metered = Billed per token by your API provider
cost-at-api-prices = ≈ { $cost } at API prices
cost-so-far = { $cost } so far
cost-tokens-free = { $tokens } tokens · free
cost-tokens-unpriced = { $tokens } tokens · price unknown
cost-unnamed-model = Unnamed model
cost-price-unknown = price unknown
cost-input = Input
cost-output = Output
cost-cache-write = Cache write
cost-cache-read = Cache read
cost-rate-free = free
# $rate is for five minutes, $long for an hour.
cost-rate-long = { $rate } (1h: { $long })
cost-consults = { $count ->
    [one] 1 consult
   *[other] { $count } consults
}
cost-sub-agents = { $count ->
    [one] 1 sub-agent
   *[other] { $count } sub-agents
}
# $who is one of the two above.
cost-subs = + { $cost } from { $who }
cost-subs-metered = + ≈ { $cost } from { $who } at API prices
cost-subs-free = + { $tokens } tokens from { $who }, free
cost-subs-unpriced = + { $tokens } tokens from { $who }, price unknown
cost-not-counted = Not counted: { $tokens } tokens without a known price
cost-agent-prices = { $agent } prices its own usage
# $day is `time-day`.
cost-provider-prices = { $provider } prices as of { $day } · { $site }

## A server of the user's own (a custom endpoint)

error-endpoint-removed = This thread's endpoint was removed. Pick another model from the model menu to go on.
error-endpoint-certificate-own = { $place } doesn't offer a secure connection Trek trusts. On your own network, http:// works too.
error-endpoint-certificate = { $place }'s certificate isn't one this computer trusts, so Trek sent nothing.
error-endpoint-timeout-own = { $place } didn't answer. Is that computer awake, on your network, and its firewall letting this one in?
error-endpoint-timeout = { $place } didn't answer in time. Try again, or check the address.
error-endpoint-nothing-answers = Nothing answers at { $place }. Is the server running, and set to answer other computers and not just itself?
error-endpoint-not-connected = { $place } didn't take the connection. Check the address and its port.
error-endpoint-unreachable = { $place } couldn't be reached: { $error }
error-endpoint-wants-key = { $name } wants a key. Add the one it was set up with in Settings → Models.
error-endpoint-key-refused = { $name } refused this key. Check it in Settings → Models.
error-endpoint-no-model = { $name } has no model called { $model }. Pick one from its list in the model menu, or type its id in Settings → Models.
error-endpoint-no-chat = { $name } has no chat endpoint at { $url }. Is the address the API's base URL? It usually ends in /v1.
# $place is an address, or `error-endpoint-moved-elsewhere`.
error-endpoint-moved = { $name } sends this address to { $place }. An endpoint's address can't be changed: add a new endpoint at that address.
error-endpoint-moved-elsewhere = somewhere else
error-endpoint-not-a-reply = { $name } answered, but not with a chat reply (it began with “{ $start }”). Is the address the API's base URL? It usually ends in /v1.
error-endpoint-empty-reply = { $name } answered, but not with a chat reply (it began with nothing). Is the address the API's base URL? It usually ends in /v1.

# Sending a thread, or a test, to the phone as a notification.
push-turn-on-first = Turn on phone notifications first: the thread goes to your phone as one, which opens it when tapped.
push-thread-sent = Sent to your phone. Tap the notification to open the thread there.
push-thread-not-sent = Couldn't send it to your phone
push-test-sent = Sent. It should be on your phone in a moment.
push-test-not-sent = Couldn't send it
# $failed is `push-thread-not-sent` or `push-test-not-sent`.
push-failed-why = { $failed }: { $error }
push-failed-no-phone = { $failed }: no phone takes notifications yet
