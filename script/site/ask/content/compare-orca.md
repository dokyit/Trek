---
order: 7
link: "Trek vs Orca"
who: "Orca"
line: "An open-source agent IDE that can also run agents over SSH and in cloud VMs. Trek keeps agents on computers you own."
product: "Orca"
about: "Orca = https://orca.dev"
agents: "Claude Code, Codex, OpenCode, Gemini CLI and any CLI agent"
platforms: "macOS, Windows, Linux, with a mobile companion in beta"
licence: "MIT"
price: "Free"
date: "2026-12-04"
checked: "2026-12-16"
checked_version: "0.4.81"
title: "Trek vs Orca: open-source apps for parallel coding agents (2026)"
description: "How Trek and Orca differ in agents, platforms, permissions, worktrees, review and undo. Facts from each product’s own pages, checked 16 December 2026."
slug: /compare/orca/
---

# Trek vs Orca

Orca is a free, open-source agent IDE from Stably AI for macOS, Windows and Linux. It runs Claude Code, Codex and other CLI agents side by side, each task in its own git worktree, with terminals, diff review and a built-in browser. Trek, also free and open source, runs API keys and local models as well as agent CLIs. By default Trek asks before an agent runs a command, except inside Codex’s own sandbox. [Orca pre-fills each agent’s permission-bypass flag for new launches](https://orca.dev/docs/agents/supported).

## At a glance

| | Trek | Orca |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [Any CLI agent](https://orca.dev/docs/agents/supported), with [34 named in its README](https://github.com/stablyai/orca). [A chat view for 19 agents](https://orca.dev/docs/agents/supported), among them Claude, Codex, Gemini CLI and GitHub Copilot. Local models come through [a community plugin](https://orca.dev/plugins) |
| Made by | Toby Dokyi, one developer | [Stably AI, the trading name of Lovecast Inc.](https://orca.dev) |
| Price | The desktop app is free, with no paid plan. The iPhone and iPad app is free too, with [optional Trek Plus](/support/#trek-plus) at $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once (US prices). Your agents’ own plans still apply | [Free and open source](https://orca.dev). [Cloud VMs bill to your own provider account](https://orca.dev/docs/ways-to-run). [Enterprise](https://orca.dev/enterprise) lists no price |
| Licence | Open source, Apache-2.0 | [Open source, MIT](https://github.com/stablyai/orca/blob/main/LICENSE) |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | [macOS 13.4 or later, and Linux as AppImage, .deb or .rpm](https://orca.dev/docs/install). [Windows 10 and 11 x64, Windows 11 ARM64](https://orca.dev/download). [A mobile companion for iOS and Android, in beta](https://orca.dev/docs/mobile) |
| Account needed | No Trek account. Each agent uses its own login | None stated for the desktop app. [Agents run on your own subscriptions](https://orca.dev/llms.txt). An Orca sign-in for [bots in Slack, GitHub or Linear](https://orca.dev/docs/bots) and for [pairing a phone through Orca Relay](https://orca.dev/docs/mobile) |
| Where agents run | Your computer, or another one running Trek | [On your computer, on an SSH host, on a Remote Orca Server, or in a cloud VM per workspace on your own provider account](https://orca.dev/docs/ways-to-run). [Remote Orca Servers are in beta](https://orca.dev/docs/remote-servers) |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | [Every task gets its own git worktree](https://orca.dev/docs/model/worktrees), with [ignored files such as .env copied or shared into it](https://orca.dev/docs/model/worktrees) and [commands that run when a worktree is created](https://orca.dev/docs/settings) |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [A diff per worktree, staged by hunk or line](https://orca.dev/docs/review/diff-viewer), and [line comments sent back to the agent](https://orca.dev/docs/review/annotate-ai-diff). [Rewind to here takes a chat back to a message, and can rewind the workspace’s files too when it has a snapshot](https://orca.dev/docs/agents/native-chat) |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [Commit, push and open a pull request in the app, with AI-drafted details](https://orca.dev/docs/review/commit-push). [Failed checks show on the worktree, and Fix broken checks hands them to an agent. GitLab and Bitbucket work too](https://orca.dev/docs/review/github) |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [A Needs You count in the sidebar](https://orca.dev/docs/model/agents-sessions), [a notification when an agent goes idle](https://orca.dev/docs/notifications), and [a single inbox, the Activity Center](https://orca.dev/docs/activity), [on by default for new users since 1.4.312 on 16 December 2026](https://github.com/stablyai/orca/releases/tag/v1.4.312) |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | [An xterm.js terminal](https://orca.dev/docs/terminal), [a Chromium browser per worktree that agents can drive](https://orca.dev/docs/browser/overview), and [the Monaco editor](https://orca.dev/docs/editing/monaco) |

## Where they are alike

Both are free and open source, for macOS, Windows and Linux, with Trek’s Linux build in preview. Each drives the agent CLIs you already use with your own logins, and [neither resells model usage](https://orca.dev/docs). Either can put work in its own git worktree, show the diff, take line comments back to the agent and open a pull request. Each has a terminal and a browser that agents can drive. Agents can use desktop apps through computer use in both, [in beta in Orca](https://orca.dev/docs/cli/computer-use). [Each can put an iOS Simulator or an Android emulator beside the agent](https://orca.dev). In Trek the Simulator needs a Mac with Xcode.

## Where they differ

Every Orca task gets its own worktree, terminal and browser tab, and a new worktree can copy in files such as `.env` and run setup commands. A Trek thread can stay in the project folder, or take a new worktree when it starts, which copies in `.env` and `.env.local` when git ignores them.

[Orca is built on Electron](https://github.com/stablyai/orca/blob/main/package.json), with the Monaco editor and an xterm.js terminal. Trek is built in Rust on GPUI.

For new launches, [Orca pre-fills each agent’s permission-bypass flag](https://orca.dev/docs/agents/supported), such as `--dangerously-skip-permissions` for Claude Code, `--dangerously-bypass-approvals-and-sandbox` for Codex and `--yolo` for Gemini CLI. Its docs give the reason that “worktrees are disposable”, and Settings › Agents › Agent Permissions switches those launches to Manual. Claude Code and Codex have an Auto choice too. By default, Trek lets agents edit files and asks before they run a command, apart from Codex, which runs commands inside its own sandbox. Full access stays locked until you turn it on in Settings.

Orca can run agents over SSH, on remote Orca servers and in cloud VMs on your own provider account. Trek keeps agents on computers you own, and adds API keys and local models from Ollama and LM Studio.

## What Orca does better

- [A longer list of agents](https://github.com/stablyai/orca#supported-agents). Its README names 34, and any agent that runs in a terminal works.
- [Agents on SSH hosts, on remote Orca servers, or in a cloud VM per workspace on your own provider account](https://orca.dev/docs/ways-to-run).
- [Worktree setup built in, with ignored files shared into each new worktree and commands that run on create](https://orca.dev/docs/model/worktrees).
- [Bots in Slack, Linear and GitHub that take a task and come back with a tested pull request, on your own Claude Code or Codex](https://github.com/stablyai/orca#orca-bots), and [a Telegram connector](https://github.com/stablyai/orca/releases/tag/v1.4.310).
- [An `orca` command line that agents use to create worktrees, run terminals, drive the browser and schedule automations](https://orca.dev/docs/cli/overview).
- [Community plugins](https://orca.dev/plugins) for themes, editors, languages and panels, and [a mobile companion for iOS and Android in beta](https://orca.dev/docs/mobile). Trek’s own phone app is for iPhone and iPad only.
- [Its install page](https://orca.dev/docs/install) lists builds for Windows 10 and 11 x64 and Windows 11 ARM64, and .deb and .rpm packages for Linux.

## What Trek does better

- Commands ask first by default.
- Beside the agent CLIs, Trek runs API keys and local models from Ollama and LM Studio itself. [In Orca, local models come through a community plugin](https://orca.dev/plugins).
- Its iPhone and iPad app is a full release on the App Store. [Orca’s mobile companion is in beta](https://orca.dev/docs/mobile), though it covers Android as well.

## FAQ

### Is this the Orca screen reader?

No. This page is about Orca the agent IDE at orca.dev, made by Stably AI. [Its install guide](https://orca.dev/docs/install) names the Linux command orca-ide so it does not clash with the GNOME Orca screen reader.

### Does Orca collect usage data?

[Its packaged desktop builds send product telemetry](https://orca.dev/docs/telemetry), which you can turn off in Settings › Privacy or with DO_NOT_TRACK=1. Its docs say the telemetry is designed to leave out file contents, prompts, agent responses and terminal output. Trek sends usage data to PostHog only if you opt in.

### Can I move from Orca to Trek?

Yes. Trek looks for the worktrees Orca left in ~/orca/workspaces and offers them under Settings › Import Threads, sessions included. Orca’s folders stay where they are ([how import works](/features/worktrees/)).

## Sources

- Trek: https://github.com/dokyit/Trek
- Orca: https://orca.dev
- Orca docs: https://orca.dev/docs
- Orca README: https://github.com/stablyai/orca
- Licence: https://github.com/stablyai/orca/blob/main/LICENSE
- Electron version (package.json): https://github.com/stablyai/orca/blob/main/package.json
- llms.txt: https://orca.dev/llms.txt
- Install: https://orca.dev/docs/install
- Download: https://orca.dev/download
- Supported agents: https://orca.dev/docs/agents/supported
- Native chat: https://orca.dev/docs/agents/native-chat
- Ways to run: https://orca.dev/docs/ways-to-run
- Remote servers: https://orca.dev/docs/remote-servers
- Enterprise: https://orca.dev/enterprise
- Bots: https://orca.dev/docs/bots
- Mobile: https://orca.dev/docs/mobile
- Worktrees: https://orca.dev/docs/model/worktrees
- Settings: https://orca.dev/docs/settings
- Diff viewer: https://orca.dev/docs/review/diff-viewer
- Annotate AI diff: https://orca.dev/docs/review/annotate-ai-diff
- Commit and push: https://orca.dev/docs/review/commit-push
- GitHub pull requests and checks: https://orca.dev/docs/review/github
- Agents and sessions: https://orca.dev/docs/model/agents-sessions
- Notifications: https://orca.dev/docs/notifications
- Activity: https://orca.dev/docs/activity
- Telemetry: https://orca.dev/docs/telemetry
- Terminal: https://orca.dev/docs/terminal
- Browser: https://orca.dev/docs/browser/overview
- Monaco editor: https://orca.dev/docs/editing/monaco
- Computer use: https://orca.dev/docs/cli/computer-use
- CLI overview: https://orca.dev/docs/cli/overview
- Plugins: https://orca.dev/plugins
- Release 1.4.312: https://github.com/stablyai/orca/releases/tag/v1.4.312
- Release 1.4.310: https://github.com/stablyai/orca/releases/tag/v1.4.310
