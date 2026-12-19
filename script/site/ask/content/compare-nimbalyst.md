---
order: 5
link: "Trek vs Nimbalyst"
who: "Nimbalyst"
line: "A visual workspace for agents, docs and mockups. Trek puts many agents in one inbox."
product: "Nimbalyst"
about: "Nimbalyst = https://nimbalyst.com/"
agents: "Claude Agent, Codex, Claude Code CLI (opt-in), and in alpha OpenCode, Copilot, Grok Build, Cursor Agent and Gemini. LM Studio for local models"
platforms: "macOS 13 or later, Windows, Linux, an iOS app"
licence: "MIT"
price: "Free. Teams is free in beta, then a paid plan"
date: "2026-12-04"
checked: "2026-12-16"
checked_version: "0.4.81"
title: "Trek vs Nimbalyst: open-source apps for coding agents (2026)"
description: "Trek and Nimbalyst compared on agents, platforms, price, worktrees and review. Facts from each product’s own pages, checked 16 December 2026."
slug: /compare/nimbalyst/
---

# Trek vs Nimbalyst

Nimbalyst is an open-source visual workspace for Claude Code, Codex and other agents, with editors for Markdown, mockups, diagrams and spreadsheets beside the agent sessions. Its sessions run in parallel, each one in its own git worktree if you ask. Trek, also open source, is built around agent threads and one inbox rather than documents.

## At a glance

| | Trek | Nimbalyst |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [Claude Agent, its own built-in Claude coding agent, and OpenAI Codex, with the Claude Code CLI as an opt-in. In alpha, OpenCode, GitHub Copilot, Grok Build, Cursor Agent, and Gemini, which it reaches through Antigravity](https://nimbalyst.com/docs/setup-nimbalyst/ai-provider-setup-and-notifications/). [Claude Agent and Codex are built in, with no CLI to install](https://nimbalyst.com/docs/getting-started/quickstart/). [Anthropic, OpenAI or LM Studio models too, which its docs say are not coding agents](https://nimbalyst.com/docs/setup-nimbalyst/ai-provider-setup-and-notifications/), and [since 0.86.4 any OpenAI-compatible endpoint for chat](https://github.com/Nimbalyst/nimbalyst/releases/tag/v0.86.4) |
| Made by | Toby Dokyi, one developer | [Nimbalyst Inc., founded by Karl Wirth and Greg Hinkle](https://nimbalyst.com/llms.txt) |
| Price | The desktop app is free, with no paid plan. The iPhone and iPad app is free too, with [optional Trek Plus](/support/#trek-plus) at $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once (US prices). Your agents’ own plans still apply | [Free to download and use, with your own agent subscription or API key](https://nimbalyst.com/). [Teams is free during its beta, and will need a paid subscription after launch](https://nimbalyst.com/docs/team-collaboration/overview/) |
| Licence | Open source, Apache-2.0 | [Open source, MIT](https://github.com/Nimbalyst/nimbalyst), [covering the desktop and iOS apps](https://nimbalyst.com/open-source/). Whether its Teams sync server is open is not stated |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | [macOS, Windows and Linux](https://nimbalyst.com/download/), [macOS 13 or later](https://github.com/Nimbalyst/nimbalyst/releases/tag/v0.84.5). [An iOS app](https://nimbalyst.com/docs/mobile/mobile-app/) |
| Account needed | No Trek account. Each agent uses its own login | [None for the desktop app](https://nimbalyst.com/). [A sign-in for the phone app](https://nimbalyst.com/docs/mobile/mobile-app/) and [for Teams](https://nimbalyst.com/docs/getting-started/quickstart/). [Claude Agent and Codex sign in with a Claude or ChatGPT plan, or an API key](https://nimbalyst.com/docs/getting-started/quickstart/) |
| Where agents run | Your computer, or another one running Trek | [On your computer. The phone app runs sessions that execute on your desktop](https://nimbalyst.com/docs/mobile/mobile-app/). [Terminal processes stop when the app closes. Their scrollback comes back on restart](https://nimbalyst.com/docs/developer-features/terminal-window/). Cloud and remote hosts are not stated on its site |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | [Optional per session, in Developer Mode, from New Worktree in the menu beside New session. Workstreams group sessions on one branch](https://nimbalyst.com/docs/developer-features/worktrees/). Setup scripts and copying `.env` into a worktree are not stated on its site |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [Red and green diffs, with keep or revert for each change or all at once](https://nimbalyst.com/docs/visual-editors-powered-by-ai/markdown-wysiwyg/ai-editing-red-green-diff-approval/), and [file history with a snapshot from just before each AI edit](https://nimbalyst.com/docs/file-management/file-history-and-restore/). [A Claude Agent session can be forked from any of your messages](https://github.com/Nimbalyst/nimbalyst/releases/tag/v0.86.4). Line comments to the agent and undo of a whole turn are not stated |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [A Pull Request mode that reviews, approves and merges, with checks grouped by status](https://nimbalyst.com/docs/developer-features/pull-request-reviews/). [Commit with AI proposes a commit for you to approve](https://nimbalyst.com/docs/developer-features/working-with-git/). Opening a new pull request from a session is not stated |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [An Awaiting input group for sessions blocked on a question, approval or permission, and a badge on the Agent icon](https://nimbalyst.com/docs/session-management/agent-window-and-session-management/). [A system notification when the app isn’t in front](https://nimbalyst.com/docs/setup-nimbalyst/ai-provider-setup-and-notifications/) |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | [A Ghostty-powered terminal, in Developer Mode](https://nimbalyst.com/docs/developer-features/terminal-window/), [a Chromium browser agents can drive](https://nimbalyst.com/docs/visual-editors-powered-by-ai/browser/), [a Monaco code editor](https://nimbalyst.com/docs/llms.txt), and [editors for Markdown, mockups, diagrams and sheets](https://nimbalyst.com/) |

## Where they are alike

Both are open source, with builds for Mac, Windows and Linux, though Trek’s Linux build is a preview. Each uses your own agent subscriptions or API keys. Either can give a session its own git worktree, show what the agent changed and let you undo it. Each has a terminal and an editor beside the agents, and a browser agents can drive. Each lets one agent bring in others.

## Where they differ

Nimbalyst is built around visual editors. Agents work beside Markdown, mockups, Excalidraw, Mermaid, data models, spreadsheets and a built-in tracker, and its Teams plan lets people edit the same docs together. Trek is built around agent threads and the inbox.

Nimbalyst runs Claude and Codex through its own integrations, so there is no CLI to install, and the Claude Code CLI is an opt-in. Trek talks to each agent’s own CLI, and each thread has its own agent and model.

[Nimbalyst’s Agent Teams, an experimental setting, let a session start teammate agents that work in parallel](https://nimbalyst.com/docs/developer-features/agent-teams-and-super-loops/). A Trek thread’s agent can consult another agent or hand it a task ([delegation](/features/delegation/)).

[Nimbalyst runs on Electron](https://github.com/Nimbalyst/nimbalyst/releases/tag/v0.84.5). Trek is a native app, written in Rust on GPUI.

## What Nimbalyst does better

- [Visual editors that agents work in with you](https://nimbalyst.com/), for WYSIWYG Markdown, HTML mockups, Excalidraw, Mermaid, data models, CSV and spreadsheets.
- [A built-in issue tracker for bugs, features, tasks and plans](https://nimbalyst.com/docs/task-management/overview/), and [a kanban of sessions by phase](https://nimbalyst.com/docs/session-management/agent-window-and-session-management/).
- [Shared editing of docs, mockups and trackers with teammates](https://nimbalyst.com/docs/team-collaboration/overview/), [free while Teams is in beta](https://nimbalyst.com/docs/team-collaboration/overview/).
- [Any file can go back to its state before an AI edit](https://nimbalyst.com/docs/file-management/file-history-and-restore/), and [pull requests are reviewed and merged in the app](https://nimbalyst.com/docs/developer-features/pull-request-reviews/).
- [An extension system and marketplace](https://nimbalyst.com/docs/extensions/extension-system-and-marketplace/). [Its diagram editor, mockups, data models and git panel are extensions on the same system you get](https://nimbalyst.com/).

## What Trek does better

- Trek runs OpenCode, Droid, Cursor, GitHub Copilot and Gemini CLI. [Nimbalyst has OpenCode, Copilot, Cursor Agent and Gemini in alpha](https://nimbalyst.com/docs/setup-nimbalyst/ai-provider-setup-and-notifications/), and its list has no Droid.
- A whole turn can be undone, and in a git repository its files go back too. In Editor mode, Trek’s editor view of a file, you can also keep or undo single hunks. [Nimbalyst keeps or reverts single changes](https://nimbalyst.com/docs/visual-editors-powered-by-ai/markdown-wysiwyg/ai-editing-red-green-diff-approval/).
- Line comments on a diff go back to the agent. [Nimbalyst’s Pull Request mode takes comments on a pull request](https://nimbalyst.com/docs/developer-features/pull-request-reviews/), and its docs don’t mention comments sent to the agent from a diff.
- Agents can run on a second computer of yours that has Trek.
- Every agent gets [computer use](/features/computer-use/), on Linux X11 as well as macOS and Windows. On a Mac with Xcode, an iOS Simulator opens in the window.

## FAQ

### Does Nimbalyst ask before an agent acts?

[It has four permission modes](https://nimbalyst.com/docs/open-safe-private-secure/permissions-and-safety/). Agent-verified, the default, sends risky or uncertain steps to the provider’s automatic reviewer, and the others are Allow everything, Allow edits only and Ask every time. Projects must be trusted first, and paths such as ~/.ssh and ~/.aws are always blocked. By default, Trek lets agents edit files and asks before they run a command.

### Do I need an account for either one?

Not for local use. Trek has no account of its own. [Nimbalyst’s desktop app needs none](https://nimbalyst.com/), and [asks you to sign in for its phone app](https://nimbalyst.com/docs/mobile/mobile-app/) and for Teams.

### Can both run local models?

Yes. [Nimbalyst lists LM Studio apart from its coding agents, and its alpha OpenCode agent works with local models too](https://nimbalyst.com/docs/setup-nimbalyst/ai-provider-setup-and-notifications/). Trek gives models from Ollama, LM Studio and llama.cpp its own agent loop and tools.

### Can I bring my Claude Code sessions?

Yes, to either one. [Nimbalyst imports them from its File menu](https://nimbalyst.com/docs/session-management/import-claude-code-sessions/), with their full history, and you can resume them. Trek imports Codex and OpenCode history as well as Claude Code’s.

## Sources

- Trek: https://github.com/dokyit/Trek
- Nimbalyst: https://nimbalyst.com/
- Release v0.86.4: https://github.com/Nimbalyst/nimbalyst/releases/tag/v0.86.4
- Download: https://nimbalyst.com/download/
- Open source: https://nimbalyst.com/open-source/
- Nimbalyst on GitHub: https://github.com/Nimbalyst/nimbalyst
- Release v0.84.5: https://github.com/Nimbalyst/nimbalyst/releases/tag/v0.84.5
- Quickstart: https://nimbalyst.com/docs/getting-started/quickstart/
- AI providers and notifications: https://nimbalyst.com/docs/setup-nimbalyst/ai-provider-setup-and-notifications/
- Mobile app: https://nimbalyst.com/docs/mobile/mobile-app/
- Terminal: https://nimbalyst.com/docs/developer-features/terminal-window/
- Worktrees: https://nimbalyst.com/docs/developer-features/worktrees/
- Red and green diffs: https://nimbalyst.com/docs/visual-editors-powered-by-ai/markdown-wysiwyg/ai-editing-red-green-diff-approval/
- File history: https://nimbalyst.com/docs/file-management/file-history-and-restore/
- Pull request reviews: https://nimbalyst.com/docs/developer-features/pull-request-reviews/
- Working with Git: https://nimbalyst.com/docs/developer-features/working-with-git/
- Sessions: https://nimbalyst.com/docs/session-management/agent-window-and-session-management/
- Import Claude Code sessions: https://nimbalyst.com/docs/session-management/import-claude-code-sessions/
- Agent Teams and Super Loops: https://nimbalyst.com/docs/developer-features/agent-teams-and-super-loops/
- Tracker overview: https://nimbalyst.com/docs/task-management/overview/
- Team collaboration: https://nimbalyst.com/docs/team-collaboration/overview/
- Extension system and marketplace: https://nimbalyst.com/docs/extensions/extension-system-and-marketplace/
- Permissions and safety: https://nimbalyst.com/docs/open-safe-private-secure/permissions-and-safety/
- Browser: https://nimbalyst.com/docs/visual-editors-powered-by-ai/browser/
- Docs index: https://nimbalyst.com/docs/llms.txt
- Site index: https://nimbalyst.com/llms.txt
