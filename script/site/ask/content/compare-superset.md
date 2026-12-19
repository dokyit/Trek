---
order: 4
link: "Trek vs Paradev (formerly Superset)"
who: "Paradev, formerly Superset"
line: "Superset is now Paradev, an open-source Mac app with a worktree for every task. Trek runs on Windows too."
product: "Paradev (was Superset)"
about: "Paradev = https://paradev.com/"
agents: "Claude Code, Codex, OpenCode, Gemini CLI, Copilot, Cursor Agent and others, 22 built in, plus custom CLI agents"
platforms: "macOS. Linux AppImage experimental. No Windows yet"
licence: "MIT, since 4 November 2026"
price: "Free for one user. Pro $20, Team $60 and Ultra $200 a user a month"
date: "2026-12-04"
checked: "2026-12-16"
checked_version: "0.4.81"
title: "Trek vs Paradev (formerly Superset): coding agents compared (2026)"
description: "Trek and Paradev, formerly Superset, compared on agents, platforms, price, worktrees and review. Facts from each product’s own pages, checked 16 December 2026."
slug: /compare/superset/
---

# Trek vs Paradev (formerly Superset)

[Superset became Paradev on 26 October 2026](https://paradev.com/blog/a-new-name). Paradev is an open-source desktop workspace, under the MIT License since 4 November 2026, that runs CLI coding agents with each task in its own git worktree and branch. They differ most on Windows, where Trek runs and Paradev doesn’t yet, and on Paradev’s paid remote and cloud options. Trek’s threads work in the project folder or in a new worktree, as you choose.

## At a glance

| | Trek | Paradev |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [22 built-in CLI agents, including Claude Code, Codex, OpenCode, Gemini CLI, Copilot and Cursor Agent](https://docs.paradev.com/agent-integration), plus [custom ones](https://docs.paradev.com/supported-agents). [A chat view for Claude Code, Codex, OpenCode, Antigravity and Pi](https://docs.paradev.com/chat), and [a terminal for the rest](https://paradev.com/) |
| Made by | Toby Dokyi, one developer | [Superset Inc., the company behind Paradev](https://paradev.com/) |
| Price | The desktop app is free, with no paid plan. The iPhone and iPad app is free too, with [optional Trek Plus](/support/#trek-plus) at $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once (US prices). Your agents’ own plans still apply | [Free for one user with local workspaces. Pro is $20 a user a month for up to 5 members, and adds cloud workspaces, remote access, automations and the phone apps. Team at $60 and Ultra at $200 have no member limit and more cloud hours](https://paradev.com/pricing) |
| Licence | Open source, Apache-2.0 | [Open source, MIT, since 4 November 2026. Before that, Elastic License 2.0](https://paradev.com/blog/paradev-is-now-mit). [Source on GitHub](https://github.com/ParadevAI/Paradev) |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | [macOS, Apple Silicon or Intel](https://docs.paradev.com/install). [A Linux x64 AppImage that is experimental and untested. Windows is planned with no date](https://docs.paradev.com/faq). [iPhone, iPad and Android apps on Pro](https://paradev.com/) |
| Account needed | No Trek account. Each agent uses its own login | [Its first-launch steps list no Paradev sign-in](https://docs.paradev.com/install). [A Paradev account for remote hosts and the phone apps](https://docs.paradev.com/remote-access). [Your own agent subscriptions and API keys](https://paradev.com/) |
| Where agents run | Your computer, or another one running Trek | [On your machine by default](https://paradev.com/pricing), in [a background daemon that keeps agents running after you quit](https://docs.paradev.com/keep-agents-running). [On another machine, over SSH too](https://docs.paradev.com/remote-access), and [in cloud workspaces that keep working with your laptop closed](https://docs.paradev.com/cloud-workspaces), [on paid plans](https://paradev.com/pricing) |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | [Every task gets its own worktree and branch by default](https://docs.paradev.com/overview), with [setup, teardown and run scripts](https://docs.paradev.com/setup-teardown-scripts). [Ignored files such as `.env` aren’t copied unless a setup command does it](https://docs.paradev.com/troubleshooting). [Ports are found, not assigned](https://docs.paradev.com/ports) |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [A changes pane to review, stage and commit](https://docs.paradev.com/diff-viewer). [Line comments to an agent from a pull request’s Code tab](https://docs.paradev.com/pull-requests). [Undo per turn in its chat, from its 1 November release notes](https://paradev.com/changelog). Whether that rolls back files is not stated |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [Push and open a pull request from the changes pane](https://docs.paradev.com/diff-viewer). [Every CI check, three merge methods, merge stacks and a merge queue](https://docs.paradev.com/pull-requests) |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [A notice when an agent finishes or pauses for input, a flag on the workspace and a dock badge](https://docs.paradev.com/agent-status). [A board with a Needs attention column](https://docs.paradev.com/workspaces). [Some agents send no waiting signal](https://docs.paradev.com/agent-status) |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | [A terminal per workspace whose sessions survive restarts](https://docs.paradev.com/terminal-integration), [a browser pane agents can drive](https://docs.paradev.com/browser), and [a file explorer and editor](https://docs.paradev.com/editor) |

## Where they are alike

Trek and Paradev are open source. Trek is free, and Paradev is free for one person working locally. Each drives the agent CLIs you already have, with your own subscriptions, and [neither resells model usage](https://docs.paradev.com/supported-agents). Either keeps parallel work apart with git worktrees, and each follows a pull request’s checks. Both have a terminal, an editor and a browser agents can drive. Each offers computer use.

## Where they differ

By default, Paradev gives every task its own worktree and a branch named from the prompt, set up by scripts you write once. A Trek thread starts in the project folder or in a new worktree, whichever you pick when it starts.

Paradev lists 22 agents and runs most of them in a terminal, with a chat view for Claude Code, Codex, OpenCode, Antigravity and Pi. Every Trek agent runs as a chat thread with its own model, and so do models on an API key and local ones from Ollama and LM Studio.

Paradev’s Linux AppImage is experimental and untested. Its paid plans add remote hosts, phone apps and cloud workspaces. Trek has no cloud option.

## What Paradev does better

- [22 built-in agents](https://docs.paradev.com/agent-integration), from Claude Code and Codex to Amp, Droid, Kiro and Devin, plus [any CLI agent you add](https://docs.paradev.com/supported-agents).
- [Setup, teardown and run scripts](https://docs.paradev.com/setup-teardown-scripts), [a ports panel](https://docs.paradev.com/ports), and [a board whose columns follow each workspace from Working to Needs review to Merged](https://docs.paradev.com/workspaces).
- [Pull requests in the app, with every check, three merge methods, merge stacks and a merge queue](https://docs.paradev.com/pull-requests).
- [Agents keep running in a background daemon when you quit the app or install an update](https://docs.paradev.com/keep-agents-running), and [a session resumes on its own after a crash](https://docs.paradev.com/agent-sessions).
- [Remote hosts](https://docs.paradev.com/remote-access) and [cloud workspaces](https://docs.paradev.com/cloud-workspaces) on its paid plans, and [automations that start sessions on a schedule or from a pull request, a Slack message or a Linear issue](https://docs.paradev.com/automations).
- A browser pane with [Design Mode](https://docs.paradev.com/browser), which sends the agent an element’s DOM, styles and a screenshot, plus DevTools and Chrome extensions.

## What Trek does better

- It runs on Windows 11 x64, where Paradev has no build yet.
- Approvals, questions and plans from every agent Trek runs land in one [inbox](/features/inbox/). [Paradev’s docs say some agents send it no waiting signal](https://docs.paradev.com/agent-status).
- Undo any turn, and in a git repository its files go back too. [Paradev’s chat has undo per turn](https://paradev.com/changelog), and its docs don’t say it rolls back files.
- Agents can run on another computer of yours for free. [Paradev’s remote access is on its Pro plan](https://paradev.com/pricing).
- Computer use is built in, on macOS, Windows and Linux X11 ([how it works](/features/computer-use/)). [Paradev’s computer skill needs a driver you install separately](https://docs.paradev.com/computer), such as Cua Driver.

## FAQ

### What happened to Superset?

It was renamed. [Its team says](https://paradev.com/blog/a-new-name) only the name, logo, website and email domain changed, and the product, accounts and workspaces stay the same. Every superset.sh page redirects to the same page on paradev.com.

### Can Paradev run on a server?

Yes. [Its MIT announcement](https://paradev.com/blog/paradev-is-now-mit) says you can run the Paradev host on an x64 or arm64 Linux server you own, or in your own cloud account, and open it from the desktop app.

### Where does each app put its worktrees?

[Paradev keeps new ones in `~/.paradev/worktrees` as ordinary git worktrees](https://docs.paradev.com/faq). Its guides for moving from [Conductor](https://docs.paradev.com/migrate-from-conductor), [T3 Code](https://docs.paradev.com/migrate-from-t3-code) or [Orca](https://docs.paradev.com/migrate-from-orca) adopt imported ones where they are. Trek keeps its own in its data folder, on a Mac under `~/Library/Application Support/dev.trek.Trek/worktrees`, on branches whose names start with `trek/`.

## Sources

- Trek: https://github.com/dokyit/Trek
- Paradev: https://paradev.com/
- A new name: https://paradev.com/blog/a-new-name
- Superset is now Paradev: https://paradev.com/blog/superset-is-now-paradev
- Paradev is now MIT: https://paradev.com/blog/paradev-is-now-mit
- Paradev on GitHub: https://github.com/ParadevAI/Paradev
- Pricing: https://paradev.com/pricing
- Changelog: https://paradev.com/changelog
- Agent integration: https://docs.paradev.com/agent-integration
- Supported agents: https://docs.paradev.com/supported-agents
- Chat: https://docs.paradev.com/chat
- Install: https://docs.paradev.com/install
- FAQ: https://docs.paradev.com/faq
- Remote access: https://docs.paradev.com/remote-access
- Keep agents running: https://docs.paradev.com/keep-agents-running
- Cloud workspaces: https://docs.paradev.com/cloud-workspaces
- Overview: https://docs.paradev.com/overview
- Setup and teardown scripts: https://docs.paradev.com/setup-teardown-scripts
- Troubleshooting: https://docs.paradev.com/troubleshooting
- Ports: https://docs.paradev.com/ports
- Changes pane: https://docs.paradev.com/diff-viewer
- Migrate from Conductor: https://docs.paradev.com/migrate-from-conductor
- Migrate from T3 Code: https://docs.paradev.com/migrate-from-t3-code
- Migrate from Orca: https://docs.paradev.com/migrate-from-orca
- Automations: https://docs.paradev.com/automations
- Pull requests: https://docs.paradev.com/pull-requests
- Agent status: https://docs.paradev.com/agent-status
- Workspaces: https://docs.paradev.com/workspaces
- Terminal: https://docs.paradev.com/terminal-integration
- Browser: https://docs.paradev.com/browser
- Editor: https://docs.paradev.com/editor
- Computer use: https://docs.paradev.com/computer
- Agent sessions: https://docs.paradev.com/agent-sessions
