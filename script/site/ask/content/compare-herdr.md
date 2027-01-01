---
order: 8
link: "Trek vs Herdr"
who: "Herdr"
line: "Terminals that keep your agents running after you quit the app. Trek shows each agent’s work as a thread."
product: "Herdr / Herdr TUI"
about: "Herdr = https://herdr.dev"
agents: "Any agent that runs in a terminal"
platforms: "macOS, Windows and Linux. The desktop app needs Apple silicon on a Mac, and has iPhone, iPad and Android apps"
licence: "Apache-2.0"
date: "2026-12-31"
checked: "2026-12-31"
checked_version: "0.4.84"
title: "Trek vs Herdr: agent threads or terminals that stay on"
description: "Herdr keeps coding agents running in terminals, here or over SSH. Trek shows each as a thread, with approvals in one inbox. Checked 31 December 2026."
slug: /compare/herdr/
---

# Trek vs Herdr

Herdr runs coding agents in real terminals that stay on after you quit the app. Trek runs them as threads, and shows their approvals, plans and changes itself. Pick Herdr if your agents must outlive the app or work on a server over SSH. Pick Trek if you want to read and answer agents in one app, without their terminal screens. We make Trek.

Herdr is two programs. [Herdr is a desktop app, and Herdr TUI is the original, which runs in your terminal](https://herdr.dev). They don’t share agents, so each has its own column here.

## At a glance

In both Herdr programs, you use each agent’s own screen. Where a row says “Up to the agent”, that screen decides.

| | Trek | Herdr | Herdr TUI |
| --- | --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Grok Build, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [Anything that runs in a terminal. Agents that report over OSC 7501, an open protocol, also show a status](https://herdr.dev) | [Anything that runs in a terminal. It reads the status of 23 agents, mostly from their screens, and a few others report their own](https://herdr.dev/tui/docs/agents/) |
| Made by | Toby Dokyi, one developer | [Herdr, Inc.](https://herdr.dev/security/) | [Herdr, Inc.](https://herdr.dev/tui/) |
| Licence | Open source, Apache-2.0 | [Open source, Apache-2.0](https://github.com/herdrdev/herdr-app) | [Open source, Apache-2.0](https://github.com/herdrdev/herdr) |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | [macOS on Apple silicon, Windows x86_64, Linux x86_64 and ARM64](https://herdr.dev/download/). [iPhone, iPad and Android apps](https://herdr.dev/mobile/) | [macOS on Intel and Apple silicon, Windows x86_64, Linux x86_64 and ARM64](https://herdr.dev/tui/docs/install/). [The phone apps don’t work with it](https://herdr.dev/mobile/) |
| Account needed | No Trek account. Each agent uses its own login | [None](https://herdr.dev) | None stated |
| Where agents run | Your computer, or another one running Trek | [Your computer, or any machine you reach over SSH](https://herdr.dev). [On Windows, inside WSL too](https://github.com/herdrdev/herdr-app/blob/master/CHANGELOG.md) | [Your computer, or any machine you reach over SSH](https://herdr.dev/tui/docs/connecting-machines/) |
| When you quit it | Agents stop, and the Inbox offers to resume a turn that was cut short. Closing only the window leaves them working | [Agents keep running](https://herdr.dev). [After a reboot you start them again, unless an agent tells Herdr how to resume it](https://github.com/herdrdev/herdr-app) | [Agents keep running. After a restart, supported agents can pick up their session](https://herdr.dev/tui/docs/session-state/) |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | [New worktree in the sidebar opens one as a space](https://github.com/herdrdev/herdr-app/blob/master/defaults/AGENTS.md). [A community layout copies local files in](https://github.com/BowgartField/herdr-layout-worktree-bootstrap) | [New worktree in the sidebar opens one as a workspace](https://herdr.dev/tui/docs/configuration/). [A community plugin can copy `.env` in](https://github.com/tdi/herdr-worktree-setup) |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [A Changes panel with diffs and a commit box](https://github.com/herdrdev/herdr-app/blob/master/CHANGELOG.md). Community mods add [line comments](https://herdr.dev/mods/quaresc/cockpit--packages--review/) and [a Reject button for each change](https://herdr.dev/mods/jbped/herdr-mods--wingman/) | Up to the agent. Community plugins add [diff comments](https://github.com/persiyanov/herdr-reviewr) and [undo of a turn](https://github.com/gokay-ai/sheep) |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [A community mod lists pull requests and failed checks](https://herdr.dev/mods/filippoliverani/sheep-it--prs/) | [A community plugin shows a pull request’s checks in the sidebar](https://github.com/wyattjoh/herdr-plugin-gh-pr) |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [The sidebar and tab show which agent needs you](https://herdr.dev), across machines. [The phone app sorts them into an Inbox](https://herdr.dev/mobile/) | [Blocked agents are marked in the sidebar](https://herdr.dev/tui/docs/agents/), across machines |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | Terminals. [A Files panel with previews](https://github.com/herdrdev/herdr-app/blob/master/defaults/AGENTS.md). Community add-ons bring [a browser agents can use](https://github.com/MattJColes/herdr-web-browser) and [Neovim](https://github.com/ChmaraX/herdr-nvim) | Terminals. Community plugins add [a browser agents can use](https://github.com/MattJColes/herdr-web-browser) and [Neovim](https://github.com/ChmaraX/herdr-nvim) |

## Where they are alike

Both are free and open source under Apache-2.0, and both use the agent CLIs and logins you already have. Each shows which agent is waiting, on your own computer and on others you add. Each can give an agent its own git worktree. In both, one agent can start another and get its answer back, [through Herdr’s command line](https://herdr.dev/core/) or [from inside a Trek thread](/features/delegation/).

## Where they differ

In Herdr you work in the agent’s own terminal, with its keys and menus. Trek talks to the agent through its protocol and draws the conversation, the approval card and the diff.

That changes what a waiting agent looks like. Herdr marks it as needing you, and you open its terminal to see why. Trek’s Inbox row gives the reason, such as `Waiting: run cargo test?`.

It also changes who asks for permission. [Herdr’s security page says it is not a sandbox or a permission broker for agents](https://herdr.dev/security/), so each agent’s own settings decide. Trek has the same four levels for every agent. By default it lets agents edit files and asks before they run a command, apart from Codex, which runs commands inside its own sandbox.

[Herdr’s desktop app sends anonymous usage counts by default](https://herdr.dev/security/), without terminal text, paths or prompts, and you can turn that off. Trek sends usage data only if you opt in.

## What Herdr does better

- [Agents keep running when you quit, update or crash the app](https://herdr.dev). Trek’s agents go on when you close its window, but stop when you quit it.
- [Any machine you reach over SSH can run agents](https://herdr.dev), such as a server or a cloud VM. Trek has to be installed and open on the other computer.
- Any agent that runs in a terminal works as it is, in its own interface.
- [You can change the app by asking an agent](https://herdr.dev/guide/). Its layout, sidebar and keys are files, and people share [layouts and mods](https://herdr.dev/gallery/).
- [Its phone app is on Android as well as iPhone and iPad](https://herdr.dev/mobile/). Trek has no Android app.
- [It can run your terminals and agents inside WSL](https://github.com/herdrdev/herdr-app/blob/master/CHANGELOG.md). Trek doesn’t.

## What Trek does better

- The [Inbox](/features/inbox/) says what each agent wants, and you answer every agent on the same kind of card.
- You read each turn’s changes in the thread, comment on a line and undo a turn, files included, in a git repository.
- It opens a pull request from a worktree thread and follows its checks.
- It runs API-key models and local models from Ollama and LM Studio itself, with no agent CLI.
- It has a [browser that agents can drive](/features/browser/), so they can check a page they changed.

## FAQ

### Is Herdr a terminal app or a desktop app?

Both exist. [Herdr TUI is the original terminal app, and Herdr is a newer desktop app built on herdr-core](https://herdr.dev). An agent you start in one doesn’t show up in the other.

### Does Herdr run on Windows?

Yes. [The desktop app has a Windows build](https://herdr.dev/download/), and [Herdr TUI’s native Windows support is generally available](https://herdr.dev/tui/docs/windows-beta/). Trek runs on Windows 11.

### Can I move from Herdr to Trek?

There is nothing to export. Herdr runs the agent CLIs themselves, so their sessions are in the agents’ own folders. When Trek starts, it lists your past Claude Code, Codex and OpenCode sessions from that computer, and you can resume them there. Finish or stop a session in Herdr first, so two apps don’t drive it at once.

### What else is like Herdr?

[Herdr alternatives](/guides/herdr-alternatives/) says which app fits which reason to leave, and who should stay.

## Sources

- Trek: https://github.com/dokyit/Trek
- Herdr: https://herdr.dev
- Herdr download: https://herdr.dev/download/
- Herdr mobile: https://herdr.dev/mobile/
- herdr-core: https://herdr.dev/core/
- Herdr guide: https://herdr.dev/guide/
- Herdr gallery: https://herdr.dev/gallery/
- Herdr security: https://herdr.dev/security/
- Herdr app on GitHub: https://github.com/herdrdev/herdr-app
- Herdr app changelog: https://github.com/herdrdev/herdr-app/blob/master/CHANGELOG.md
- Herdr app guide for agents: https://github.com/herdrdev/herdr-app/blob/master/defaults/AGENTS.md
- Herdr TUI: https://herdr.dev/tui/
- Herdr TUI on GitHub: https://github.com/herdrdev/herdr
- Herdr TUI, install: https://herdr.dev/tui/docs/install/
- Herdr TUI, agents: https://herdr.dev/tui/docs/agents/
- Herdr TUI, connecting machines: https://herdr.dev/tui/docs/connecting-machines/
- Herdr TUI, session state: https://herdr.dev/tui/docs/session-state/
- Herdr TUI, configuration: https://herdr.dev/tui/docs/configuration/
- Herdr TUI, Windows support: https://herdr.dev/tui/docs/windows-beta/
- herdr-reviewr, a community plugin: https://github.com/persiyanov/herdr-reviewr
- Sheep, a community plugin: https://github.com/gokay-ai/sheep
- herdr-worktree-setup, a community plugin: https://github.com/tdi/herdr-worktree-setup
- herdr-plugin-gh-pr, a community plugin: https://github.com/wyattjoh/herdr-plugin-gh-pr
- herdr-web-browser, a community plugin: https://github.com/MattJColes/herdr-web-browser
- herdr-nvim, a community add-on: https://github.com/ChmaraX/herdr-nvim
- Cockpit review, a community mod: https://herdr.dev/mods/quaresc/cockpit--packages--review/
- Wingman, a community mod: https://herdr.dev/mods/jbped/herdr-mods--wingman/
- PR Inbox, a community mod: https://herdr.dev/mods/filippoliverani/sheep-it--prs/
- Worktree bootstrap, a community layout: https://github.com/BowgartField/herdr-layout-worktree-bootstrap
