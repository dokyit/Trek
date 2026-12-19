---
order: 9
link: "Trek vs Vibe Kanban"
who: "Vibe Kanban"
line: "A local web app with a worktree per workspace. Trek is a desktop app with an inbox."
product: "Vibe Kanban"
about: "Vibe Kanban = https://www.vibekanban.com/"
agents: "Claude Code, Codex, Gemini CLI, GitHub Copilot, Amp, Cursor, OpenCode, Droid, Qwen Code, ACP agents"
platforms: "macOS, Windows, Linux, in a browser or a desktop window"
licence: "Apache-2.0"
price: "Free. Its hosted cloud is shutting down"
date: "2026-12-04"
checked: "2026-12-16"
checked_version: "0.4.81"
title: "Trek vs Vibe Kanban: parallel coding agents compared (2026)"
description: "How Trek and Vibe Kanban differ, and where Vibe Kanban stands since its company closed. Facts from each product’s own pages, checked 16 December 2026."
slug: /compare/vibe-kanban/
---

# Trek vs Vibe Kanban

Vibe Kanban is a free, open-source app that runs coding agents in parallel, each workspace in its own git worktree. Its company, Bloop, [closed on 10 April 2026](https://www.vibekanban.com/blog/shutdown), and one maintainer keeps it going. Vibe Kanban runs as a local server that you use in your browser. Trek is a desktop app, and its threads take a worktree only when you choose.

## At a glance

| | Trek | Vibe Kanban |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [Claude Code, Codex, GitHub Copilot CLI, Gemini CLI, Amp, Cursor Agent CLI, OpenCode, Factory Droid, Claude Code Router and Qwen Code](https://vibekanban.com/docs/supported-coding-agents), and [agents from the ACP registry](https://github.com/BloopAI/vibe-kanban/releases/tag/v0.1.46.1794744340) |
| Made by | Toby Dokyi, one developer | [Bloop, which shut down on 10 April 2026](https://www.vibekanban.com/blog/shutdown). [One maintainer keeps it going](https://github.com/BloopAI/vibe-kanban/issues/3444) |
| Price | The desktop app is free, with no paid plan. The iPhone and iPad app is free too, with [optional Trek Plus](/support/#trek-plus) at $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once (US prices). Your agents’ own plans still apply | Free and [open source](https://github.com/BloopAI/vibe-kanban/blob/main/LICENSE). [Paid subscriptions ended when its company shut down](https://www.vibekanban.com/blog/shutdown), though [its pricing page still lists them](https://www.vibekanban.com/pricing) |
| Licence | Open source, Apache-2.0 | [Open source, Apache-2.0](https://github.com/BloopAI/vibe-kanban/blob/main/LICENSE) |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | [macOS, Windows and Linux, on x64 and ARM64](https://github.com/BloopAI/vibe-kanban/releases/tag/v0.1.48.1796459290). [It runs with npx and opens in your browser](https://vibekanban.com/docs/getting-started), or in [a desktop window with the desktop flag](https://vibekanban.com/docs/self-hosting/overview) |
| Account needed | No Trek account. Each agent uses its own login | [None for local use](https://vibekanban.com/docs/getting-started). [The board, issues and remote access need a self-hosted Vibe Kanban Cloud server and a sign-in](https://vibekanban.com/docs/getting-started). [Pull requests need the GitHub CLI signed in](https://vibekanban.com/docs/integrations/github-integration) |
| Where agents run | Your computer, or another one running Trek | [On your machine](https://www.vibekanban.com/docs), or on [a server you run it on, reached over a tunnel](https://github.com/BloopAI/vibe-kanban) |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | [A git worktree for each workspace, made for you](https://vibekanban.com/docs/getting-started), with [several repos in one workspace](https://vibekanban.com/docs/workspaces/multi-repo-sessions), [setup and cleanup scripts](https://vibekanban.com/docs/settings/projects-repositories), and [a list of files such as .env to copy in](https://github.com/BloopAI/vibe-kanban/blob/main/packages/web-core/src/i18n/locales/en/settings.json) |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [A diff with line comments sent to the agent together](https://vibekanban.com/docs/reviewing-code). [Editing a message branches the chat](https://vibekanban.com/docs/workspaces/chat-interface). Whether that reverts files is not stated on its site |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [Pull requests with AI-written descriptions, as drafts if you like](https://vibekanban.com/docs/workspaces/git-operations), through [the GitHub CLI](https://vibekanban.com/docs/integrations/github-integration). [A badge with the linked pull request’s status](https://vibekanban.com/docs/workspaces/interface) |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [A Needs Attention status with a raised hand on the workspace](https://vibekanban.com/docs/workspaces/interface), with [sounds and browser notifications](https://vibekanban.com/docs/settings/general) |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | [An xterm.js terminal](https://vibekanban.com/docs/workspaces/interface), [a preview browser with devtools](https://vibekanban.com/docs/browser-testing), and [the editor you already use, opened from the app](https://vibekanban.com/docs/settings/general). Whether agents can drive the preview is not stated |

## Where they are alike

Both are free and open source under Apache-2.0, and each runs on macOS, Windows and Linux. Trek’s Linux build is a preview. Each drives agent CLIs you have installed and signed in to. Either can put work in its own git worktree, show a diff and take line comments back to the agent, and each flags work that waits on your approval.

## Where they differ

Every Vibe Kanban workspace gets its own worktree, and one workspace can hold several repos. Trek gives a thread a new worktree only when you pick New worktree as it starts. Otherwise the thread works in the project folder.

Vibe Kanban runs agent CLIs, such as Claude Code, Codex, Gemini CLI and Qwen Code, and agents from the ACP registry. Trek also runs API keys and local models, such as Ollama and LM Studio.

Vibe Kanban opens the editor you already use, and Trek has an editor inside the app.

## What Vibe Kanban does better

- [Several repos in one workspace, each with its own git state](https://vibekanban.com/docs/workspaces/multi-repo-sessions).
- [Setup and cleanup scripts per repo](https://vibekanban.com/docs/settings/projects-repositories), and [an archive script too](https://github.com/BloopAI/vibe-kanban/blob/main/packages/web-core/src/i18n/locales/en/settings.json).
- [A preview browser with devtools, phone and responsive frames, and a click on a component that sends its details to the agent](https://vibekanban.com/docs/browser-testing).
- [A local MCP server, so MCP clients on your computer can start workspaces and sessions](https://vibekanban.com/docs/integrations/vibe-kanban-mcp-server).
- [A browser interface you can serve from a remote machine and reach over a tunnel](https://github.com/BloopAI/vibe-kanban#remote-deployment).

## What Trek does better

- Waiting threads rise to the top of one [inbox](/features/inbox/) that says what each needs. [Vibe Kanban marks the workspace with a raised hand](https://vibekanban.com/docs/workspaces/interface).
- Agents can drive Trek’s [browser](/features/browser/) themselves. [Vibe Kanban’s docs don’t say agents can drive its preview browser](https://vibekanban.com/docs/browser-testing).
- You can undo any turn, and in a git repository its files go back as well. [Editing a message in Vibe Kanban branches the chat](https://vibekanban.com/docs/workspaces/chat-interface).
- Models on an API key, or local ones in Ollama and LM Studio, run as agents in Trek. [Every agent on Vibe Kanban’s list is a CLI](https://vibekanban.com/docs/supported-coding-agents).
- Trek’s agents can work in other desktop apps ([computer use](/features/computer-use/)), and a Mac with Xcode adds an iOS Simulator beside them.

## FAQ

### Is Vibe Kanban still maintained?

Yes, in a smaller form. [Its README now says Vibe Kanban is sunsetting](https://github.com/BloopAI/vibe-kanban), but [its maintainer wrote on 1 December 2026](https://github.com/BloopAI/vibe-kanban/issues/3444) that it is still maintained, by one person, as a local-first app. [Its latest release was 0.1.48, on 5 December 2026](https://github.com/BloopAI/vibe-kanban/releases/tag/v0.1.48.1796459290), which fixed five security issues.

### Does Vibe Kanban still have a kanban board?

Not for local use. [The same comment](https://github.com/BloopAI/vibe-kanban/issues/3444) says the kanban board, issues and projects were part of the cloud and have been retired, and that re-adding them as a local feature is under consideration. [Its docs still say the board needs a self-hosted Vibe Kanban Cloud server](https://vibekanban.com/docs/getting-started).

### Does Vibe Kanban collect usage data?

No. [Since release 0.1.46](https://github.com/BloopAI/vibe-kanban/releases/tag/v0.1.46.1794744340), its settings say this version doesn’t collect usage analytics or crash reports. Trek asks before it sends any usage data to PostHog.

## Sources

- Trek: https://github.com/dokyit/Trek
- Vibe Kanban: https://www.vibekanban.com/
- Vibe Kanban README: https://github.com/BloopAI/vibe-kanban
- Goodbye bloop (shutdown post, 10 April 2026): https://www.vibekanban.com/blog/shutdown
- Maintainer’s comment, 1 December 2026: https://github.com/BloopAI/vibe-kanban/issues/3444
- Licence: https://github.com/BloopAI/vibe-kanban/blob/main/LICENSE
- Pricing: https://www.vibekanban.com/pricing
- Release 0.1.48: https://github.com/BloopAI/vibe-kanban/releases/tag/v0.1.48.1796459290
- Release 0.1.46: https://github.com/BloopAI/vibe-kanban/releases/tag/v0.1.46.1794744340
- Docs: https://www.vibekanban.com/docs
- Getting started: https://vibekanban.com/docs/getting-started
- Supported coding agents: https://vibekanban.com/docs/supported-coding-agents
- Self-hosting: https://vibekanban.com/docs/self-hosting/overview
- GitHub integration: https://vibekanban.com/docs/integrations/github-integration
- Multi-repo workspaces: https://vibekanban.com/docs/workspaces/multi-repo-sessions
- Projects and repositories: https://vibekanban.com/docs/settings/projects-repositories
- Settings strings (Copy Files): https://github.com/BloopAI/vibe-kanban/blob/main/packages/web-core/src/i18n/locales/en/settings.json
- Reviewing code: https://vibekanban.com/docs/reviewing-code
- Git operations: https://vibekanban.com/docs/workspaces/git-operations
- Chat interface: https://vibekanban.com/docs/workspaces/chat-interface
- Workspace interface: https://vibekanban.com/docs/workspaces/interface
- General settings: https://vibekanban.com/docs/settings/general
- Browser testing: https://vibekanban.com/docs/browser-testing
- MCP server: https://vibekanban.com/docs/integrations/vibe-kanban-mcp-server
