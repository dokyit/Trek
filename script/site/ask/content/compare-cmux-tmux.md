---
order: 8
link: "Trek vs cmux and tmux"
who: "cmux or tmux"
line: "Terminals that run any agent in panes. Trek shows each agent’s work as a thread."
product: "cmux / tmux"
about: "cmux = https://cmux.com | tmux = https://github.com/tmux/tmux"
agents: "Any agent that runs in a terminal"
platforms: "cmux on macOS 14 or later. tmux on Linux, macOS, the BSDs and Solaris"
licence: "cmux GPL-3.0-or-later, server parts BUSL-1.1. tmux ISC"
price: "Free. cmux cloud plans from $15 a month"
date: "2026-12-04"
checked: "2026-12-04"
checked_version: "0.4.75"
title: "Trek vs cmux and tmux: an app for agents or a terminal (2026)"
description: "How Trek differs from cmux and tmux, two terminals people run coding agents in. Facts from each product’s own pages, checked 4 December 2026."
slug: /compare/cmux-tmux/
---

# Trek vs cmux and tmux

cmux and tmux are terminals, so any coding agent that runs in a terminal runs in them. cmux is a native macOS terminal built on Ghostty with notifications for agents, and tmux is a terminal multiplexer whose sessions keep running after you disconnect. Trek is an app rather than a terminal. It runs the agent CLIs itself and shows their work as threads, with a terminal beside each one.

## At a glance

Because cmux and tmux are terminals, many rows below read “Whatever the agent in it does”. The agent’s own interface decides how approvals, undo and worktrees work there.

| | Trek | cmux | tmux |
| --- | --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [Any agent that runs in a terminal, such as Claude Code, Codex, OpenCode and Gemini CLI](https://cmux.com) | [Any program that runs in a terminal](https://github.com/tmux/tmux/blob/master/tmux.1). Its docs don’t mention coding agents |
| Made by | Toby Dokyi, one developer | [Manaflow, Inc.](https://github.com/manaflow-ai/cmux/blob/main/LICENSE) | [Its contributors. Its licence names no company](https://github.com/tmux/tmux/blob/master/COPYING) |
| Price | The desktop app is free, with no paid plan. The iPhone and iPad app is free too, with [optional Trek Plus](/support/#trek-plus) at $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once (US prices). Your agents’ own plans still apply | [The macOS app is free. Paid plans from $15 a month add cloud VMs](https://cmux.com/pricing) | [Free to use under its licence](https://github.com/tmux/tmux/blob/master/COPYING) |
| Licence | Open source, Apache-2.0 | [Open source, GPL-3.0-or-later. Its server parts are BUSL-1.1](https://github.com/manaflow-ai/cmux/blob/main/LICENSE) | [Open source, ISC](https://github.com/tmux/tmux/blob/master/COPYING) |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | [macOS 14 or later](https://cmux.com/docs/getting-started). [A waitlist for other platforms](https://cmux.com). [An iOS app in beta on TestFlight](https://cmux.com/docs/ios) | [OpenBSD, FreeBSD, NetBSD, Linux, macOS and Solaris](https://github.com/tmux/tmux). Windows is not stated |
| Account needed | No Trek account. Each agent uses its own login | [None to use the terminal](https://cmux.com/llms.txt). [A signed-in account and a paid plan for cloud machines](https://cmux.com/docs/cloud) | None |
| Where agents run | Your computer, or another one running Trek | On your Mac, on [remote machines over SSH](https://cmux.com/docs/ssh) or [remote tmux](https://cmux.com/docs/remote-tmux) (beta), or on [cmux Cloud machines on paid plans](https://cmux.com/docs/cloud) | [Wherever tmux runs, on your computer or a server over SSH. Sessions survive a dropped connection](https://github.com/tmux/tmux/blob/master/tmux.1) |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | Whatever the agent in it does. Its docs show [a custom command that adds a git worktree and runs Codex and Claude Code in it](https://cmux.com/docs/custom-commands) | Whatever the agent in it does |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [A diff viewer](https://cmux.com/docs/configuration) with [line comments you can hand to an agent](https://cmux.com/docs/changelog). Undo is whatever the agent in it does | Whatever the agent in it does |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [The sidebar shows a linked pull request’s status and number](https://github.com/manaflow-ai/cmux). Opening one from the app is not stated | Whatever the agent in it does |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [Rings around panes, unread badges, a notification popover and a macOS notification](https://cmux.com) when an agent signals it, and [a shortcut to the latest unread](https://cmux.com/docs/notifications) | Whatever the agent in it does. [tmux can highlight a window on activity, a bell or silence](https://github.com/tmux/tmux/blob/master/tmux.1) |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | [A terminal drawn with libghostty](https://github.com/manaflow-ai/cmux), [a browser pane agents can drive](https://cmux.com/docs/browser-automation), and [a built-in file editor](https://cmux.com/docs/configuration) | [A terminal multiplexer that runs inside your terminal](https://github.com/tmux/tmux). No browser or editor |

## Where they are alike

All three run the agent CLIs you install, and all three are open source. In each, an agent can run on a remote machine as well as your own. cmux and Trek each have a browser pane that agents can drive, and line comments on a diff that go back to an agent. Both also offer computer use on a Mac, which [cmux gives to Claude Code and Codex sessions](https://cmux.com/docs/computer-use).

## Where they differ

In cmux and tmux you see each agent’s own terminal interface, with its own keys and screens. Trek reads the agent’s protocol and shows its approvals, plans and diffs in a thread. cmux’s preview rewrite, cmux NEXT, adds [agent chats with messages, tool calls and diffs](https://cmux.com/docs/nightly/next/agents).

## What cmux or tmux does better

- [Any agent that runs in a terminal works as it is, in its own interface](https://cmux.com).
- [tmux sessions keep running after you detach or an SSH connection drops](https://github.com/tmux/tmux/blob/master/tmux.1), so agents on a server go on working.
- Everything is scriptable. [cmux has a CLI and a Unix socket for every command](https://cmux.com/docs/api), and [tmux has send-keys, capture-pane, hooks and control mode](https://github.com/tmux/tmux/blob/master/tmux.1).
- [cmux is a native Swift and AppKit app that draws with libghostty and reads your Ghostty config](https://github.com/manaflow-ai/cmux).
- cmux works on remote machines [over SSH and mosh](https://cmux.com/docs/ssh), [attaches to remote tmux sessions](https://cmux.com/docs/remote-tmux), and offers [cloud machines on paid plans](https://cmux.com/docs/cloud).
- [cmux restores windows, panes and working directories after a relaunch, and supported agents resume from their saved session IDs](https://github.com/manaflow-ai/cmux#are-my-sessions-saved).

## What Trek does better

- Approvals, questions and plans come to Trek from the agent itself, so the [inbox](/features/inbox/) says what each one needs. [cmux rings a pane when the agent in it sends a signal](https://cmux.com).
- Each turn’s changes show in the thread, and undoing a turn restores its files in a git repository. In cmux and tmux, undo is whatever the agent in the pane does.
- A thread can work in a new git worktree on a branch of its own, picked when it starts ([worktrees](/features/worktrees/)). [cmux’s docs show a custom command you write to add one](https://cmux.com/docs/custom-commands).
- It runs on Windows 11 as well as macOS 13 and later, with Linux in preview. [cmux needs macOS 14 or later](https://cmux.com/docs/getting-started).
- Beside the agent CLIs, a thread can run a model on an API key, or a local one from Ollama, LM Studio or llama.cpp. cmux and tmux run whatever agent you start in a pane.

## FAQ

### Can cmux run open-weight models?

[In its preview rewrite, cmux NEXT, yes](https://cmux.com/docs/nightly/next/open-models). You point an agent at any server that speaks the OpenAI-compatible Chat Completions API, on the Mac, on your own GPU machine or on your team’s server. Trek’s own agent loop drives Ollama, LM Studio and llama.cpp models.

### Does an agent’s own terminal interface show in a Trek thread?

No. A Trek thread runs the agent through its own protocol, such as Claude Code’s stream-json, Codex’s app-server or ACP, so the agent’s own key bindings and full-screen interface aren’t there.

## Sources

- Trek: https://github.com/dokyit/Trek
- cmux: https://cmux.com
- cmux README: https://github.com/manaflow-ai/cmux
- cmux licence: https://github.com/manaflow-ai/cmux/blob/main/LICENSE
- cmux llms.txt: https://cmux.com/llms.txt
- cmux pricing: https://cmux.com/pricing
- cmux getting started: https://cmux.com/docs/getting-started
- cmux iOS: https://cmux.com/docs/ios
- cmux Cloud: https://cmux.com/docs/cloud
- cmux SSH: https://cmux.com/docs/ssh
- cmux remote tmux: https://cmux.com/docs/remote-tmux
- cmux custom commands: https://cmux.com/docs/custom-commands
- cmux configuration: https://cmux.com/docs/configuration
- cmux changelog: https://cmux.com/docs/changelog
- cmux notifications: https://cmux.com/docs/notifications
- cmux browser automation: https://cmux.com/docs/browser-automation
- cmux computer use: https://cmux.com/docs/computer-use
- cmux API: https://cmux.com/docs/api
- cmux NEXT: https://cmux.com/next
- cmux NEXT agents: https://cmux.com/docs/nightly/next/agents
- cmux NEXT open-weight models: https://cmux.com/docs/nightly/next/open-models
- cmux NEXT plans: https://cmux.com/docs/nightly/next/plans
- tmux: https://github.com/tmux/tmux
- tmux licence: https://github.com/tmux/tmux/blob/master/COPYING
- tmux manual: https://github.com/tmux/tmux/blob/master/tmux.1
