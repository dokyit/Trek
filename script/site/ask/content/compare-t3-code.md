---
order: 6
link: "Trek vs T3 Code"
who: "T3 Code"
line: "One server with desktop, web and phone clients. Trek is one desktop app built in Rust."
product: "T3 Code"
about: "T3 Code = https://t3.codes/"
agents: "Claude Code, Codex, Grok Build, OpenCode, ACP agents"
platforms: "macOS, Windows, Linux, web, iOS and Android"
licence: "MIT"
price: "Free"
date: "2026-12-04"
checked: "2026-12-16"
checked_version: "0.4.81"
title: "Trek vs T3 Code: open-source apps for coding agents compared (2026)"
description: "How Trek and T3 Code differ in agents, platforms, accounts, worktrees, review and undo. Facts from each product’s own pages, checked 16 December 2026."
slug: /compare/t3-code/
---

# Trek vs T3 Code

T3 Code is a free, open-source app from T3 Tools that runs the coding agents on your machine behind one server, with desktop, web and phone clients. Trek runs those agents in one desktop window instead. Both drive the agents you are already signed in to. They differ most on T3 Code’s server and clients, and Trek’s local models.

## At a glance

| | Trek | T3 Code |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [Claude Code, Codex, Grok Build, Antigravity, OpenCode, Kiro, Pi, Muse Code, fx and any ACP agent](https://t3.codes/docs), with [GitHub Copilot from the ACP Registry](https://t3.codes/docs/install). [Its Cursor integration is now Grok Build](https://t3.codes/docs/cursor). [API keys and OpenRouter, yes. Local models, no](https://t3.codes/docs/faq) |
| Made by | Toby Dokyi, one developer | [T3 Tools Inc.](https://github.com/pingdotgg/t3code/blob/main/LICENSE) |
| Price | The desktop app is free, with no paid plan. The iPhone and iPad app is free too, with [optional Trek Plus](/support/#trek-plus) at $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once (US prices). Your agents’ own plans still apply | [Free. Its relay, T3 Connect, is free for up to 3 host machines](https://t3.codes/docs/faq). [A paid T3 Chat account raises that to 10 or 100](https://t3.codes/docs/remote-access) |
| Licence | Open source, Apache-2.0 | [Open source, MIT](https://github.com/pingdotgg/t3code/blob/main/LICENSE) |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | [macOS, Windows 10 and 11, Linux, and apps for iPhone, iPad and Android](https://t3.codes/download). [A web app](https://t3.codes/docs) |
| Account needed | No Trek account. Each agent uses its own login | [A signed-in agent on the host machine](https://t3.codes/docs). A T3 Connect account for [its relay](https://t3.codes/docs/remote-access), [the hosted web app](https://t3.codes/docs/welcome-page) and [phone push](https://t3.codes/docs/mobile-notifications). [Your local network and Tailscale work without it](https://t3.codes/docs/remote-access) |
| Where agents run | Your computer, or another one running Trek | [Wherever its server runs, on a desktop, a server or a VPS](https://t3.codes/docs/faq), including [SSH hosts](https://t3.codes/docs/remote-access) and [WSL](https://t3.codes/docs/install) |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | [Run a thread in the project’s checkout, or in a new worktree](https://t3.codes/docs), with [scripts that run on worktree create](https://t3.codes/docs/t3-json) |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [Turn, uncommitted and branch diffs, with line comments for the agent](https://t3.codes/docs/diffs). [Edit from here rewinds the chat, and can revert files in worktree threads that no other session shares](https://t3.codes/docs/composer) |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [Commit, push and open a pull request with one button](https://github.com/pingdotgg/t3code). [GitHub, GitLab, Forgejo, Gitea, Bitbucket, Azure DevOps, GitCafe, Cursor Origin and TanStack Source, and an agent that can watch a pull request and wake on failed checks](https://t3.codes/docs/source-control) |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [A thread returns to the top of Active when it finishes, fails or needs input](https://t3.codes/docs/thread-sidebar). [Push alerts on iOS and Android](https://t3.codes/docs/mobile-notifications) |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | [Terminals on the host machine](https://t3.codes/docs/terminal), [a browser agents can drive](https://t3.codes/docs/browser), and [files you can edit beside the conversation](https://t3.codes/docs/diffs) |

## Where they are alike

Both are free and open source, with desktop builds for macOS, Windows and Linux, where Trek’s is a preview. Each drives the agent CLIs you have installed, and [neither resells model usage](https://t3.codes/docs). A thread can work in the project folder or in a new worktree in either app. Each shows the diff, takes line comments back to the agent, and commits and pushes from the app. You can change model in a thread in both, and each has a terminal and a browser that agents can drive. Each also puts [an iOS Simulator, an Android emulator or an Android phone beside a thread](https://t3.codes/docs/devices) for agents to use. The Simulator needs a Mac with Xcode.

## Where they differ

T3 Code runs one server that several clients share. There is a desktop app, a web app, and phone apps in the App Store and Google Play. You reach the server over your local network, Tailscale, SSH or T3 Connect. [Its desktop app is built on Electron](https://github.com/pingdotgg/t3code/blob/main/apps/desktop/package.json).

Trek is one desktop app, written in Rust on GPUI, with an iPhone and iPad app that pairs with it. To use a second computer, you install Trek there too.

[In T3 Code, a local server such as Ollama can write thread titles, branch names and commit messages](https://t3.codes/docs/text-generation), and [Edit from here reverts files only in a worktree thread that no other session shares](https://t3.codes/docs/composer).

[T3 Code commits, pushes and opens a pull request with one button](https://github.com/pingdotgg/t3code), on [GitHub or any of eight other git hosts](https://t3.codes/docs/source-control). Trek opens a pull request from a worktree thread, through the GitHub CLI.

## What T3 Code does better

- [One server that desktop, web and phone clients share](https://t3.codes/docs/faq), so agents can run on a server, a VPS, [an SSH host](https://t3.codes/docs/remote-access) or [WSL](https://t3.codes/docs/install).
- [An Android app in Google Play as well as one in the App Store](https://t3.codes/download). Trek has no Android app, and an Android phone uses it [in the browser](/remote/).
- [A desktop app for Windows 10 as well as 11](https://t3.codes/download).
- [Source control on GitLab, Forgejo, Gitea, Bitbucket, Azure DevOps and three more hosts, as well as GitHub](https://t3.codes/docs/source-control).
- [The same prompt sent to several models at once, each in its own thread and worktree](https://t3.codes/docs/thread-sidebar).
- [Outside agents and MCP clients can read, start and message its threads over MCP](https://t3.codes/docs/outside-agents).

## What Trek does better

- It runs local models, such as Ollama and LM Studio, as well as API keys. [T3 Code’s FAQ says its agents don’t run on local models](https://t3.codes/docs/faq).
- In the [inbox](/features/inbox/), each waiting thread’s row says what it needs, such as the command it wants to run. [T3 Code moves a thread back to the top of Active when it finishes, fails or needs input](https://t3.codes/docs/thread-sidebar).
- Undo works on any turn, in worktree threads and the project folder alike, when the project is a git repository. [T3 Code reverts files only in worktree threads no other thread shares](https://t3.codes/docs/composer).

## FAQ

### How does T3 Code reach an SSH host?

[Its desktop app downloads its runtime to ~/.t3/runtime](https://t3.codes/docs/remote-access) on a Linux or Apple Silicon Mac host, starts or reuses a server, and forwards the ports for you. Trek reaches another computer only when Trek runs there too.

### Does T3 Code still support Cursor?

Through Grok Build, which [runs locally on the Cursor SDK bundled with T3 Code](https://t3.codes/docs/providers-grok) and still reads CURSOR_API_KEY.

### Can I move from T3 Code to Trek?

Yes. Settings › Import Threads lists the worktrees T3 Code left in ~/.t3/worktrees, and bringing them over makes each one a project and thread in Trek, with its agent session. The worktrees stay put ([details](/features/worktrees/)).

### Are there other apps like these two?

Yes. [T3 Code alternatives](/guides/t3-code-alternatives/) says who should stay with T3 Code and which app suits which need, and [a ranking](/guides/best-apps-to-run-coding-agents/) scores 15 apps on seven criteria.

## Sources

- Trek: https://github.com/dokyit/Trek
- T3 Code: https://t3.codes/
- T3 Code README: https://github.com/pingdotgg/t3code
- Licence: https://github.com/pingdotgg/t3code/blob/main/LICENSE
- Electron version (desktop package.json): https://github.com/pingdotgg/t3code/blob/main/apps/desktop/package.json
- Docs: https://t3.codes/docs
- Install: https://t3.codes/docs/install
- Cursor: https://t3.codes/docs/cursor
- Grok Build: https://t3.codes/docs/providers-grok
- FAQ: https://t3.codes/docs/faq
- Download: https://t3.codes/download
- Remote access: https://t3.codes/docs/remote-access
- Welcome page: https://t3.codes/docs/welcome-page
- Mobile notifications: https://t3.codes/docs/mobile-notifications
- t3.json: https://t3.codes/docs/t3-json
- Diffs: https://t3.codes/docs/diffs
- Composer: https://t3.codes/docs/composer
- Thread sidebar: https://t3.codes/docs/thread-sidebar
- Terminal: https://t3.codes/docs/terminal
- Browser: https://t3.codes/docs/browser
- Source control: https://t3.codes/docs/source-control
- Text generation models: https://t3.codes/docs/text-generation
- Devices: https://t3.codes/docs/devices
- Outside agents: https://t3.codes/docs/outside-agents
