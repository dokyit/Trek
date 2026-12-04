---
title: "Trek vs Claude desktop: two ways to run Claude Code"
description: "Trek and the Claude desktop app's Code tab compared: agents, price, platforms, accounts, review, undo and worktrees. Facts from each product's own pages."
slug: /compare/claude-desktop/
---

# Trek vs Claude desktop

Both apps put Claude Code in a window, so you can run sessions and review changes without living in a terminal. The Claude desktop app is Anthropic's own, with Claude Code in its Code tab. Trek is a free, open-source desktop app that runs Claude Code next to Codex and other agents from one inbox.

## At a glance

| | Trek | Claude desktop (Code tab) |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Cursor, GitHub Copilot and more, any ACP agent, API keys and local models | Claude Code, with a model picker |
| Price | Free. Your agents' own plans still apply | Claude Code needs a Pro, Max, Ultra, Team or Enterprise plan, or a third-party provider such as Amazon Bedrock |
| Source | Open source, Apache-2.0 | Not stated on its site |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (a preview) | macOS, Windows x64 and ARM64, Linux (beta, Ubuntu and Debian) |
| Account needed | No Trek account. Each agent uses its own login | A Claude account, or a third-party provider set up for the app |
| Where agents run | On your computer, or on another computer of yours that runs Trek | Local, Cloud, SSH, or WSL on Windows |
| Review and undo | Changes per turn, keep or undo by hunk, undo any turn and files roll back | Diff view with line comments, and a code review card. Undo of a turn: not stated on its desktop pages |
| Worktrees | Pick Local (the project folder) or New worktree (a branch of its own) when a thread starts | A Git worktree per session, off by default |
| Terminal, browser, editor | A real terminal, a Browser agents can drive, an editor | Terminal, Browser pane, file pane that edits files in local sessions |

## Where they are alike

Both run several sessions at once and list them in a sidebar. Both show a diff of what the agent changed. Both can put a session in its own Git worktree. Both follow a pull request's CI checks, and both have a terminal and a browser beside the chat. Both have an iOS Simulator pane and computer use on a Mac.

## Where they differ

Trek runs many agents. It drives each vendor's own CLI, so Claude Code, Codex and the rest work with the logins you already have, and Trek never reads or stores those credentials. The Code tab runs Claude Code.

Trek's sidebar is an inbox. A thread that waits on an approval, a question or a plan goes to the top, with the reason in words.

Claude desktop can run a session in the cloud, on Anthropic-managed infrastructure, and it continues if you close the app. It can also run over SSH on a remote machine. Trek runs agents on your computer, or on another of your computers that runs Trek and is paired with it.

Claude desktop includes Claude Code, so there is no CLI to install. Trek uses the CLIs on your machine.

## Pick Trek if

- You use Claude Code and at least one other agent, and want them in one window.
- You want one agent to ask another for a second opinion.
- You want an open-source app you can read and build.
- You want one inbox that puts the thread waiting on you on top.

## Pick Claude desktop if

- Claude Code is the only agent you use.
- You want cloud sessions that keep going with the app closed, or SSH and WSL sessions.
- You want the app made and supported by Anthropic, with nothing else to install.
- You want Anthropic's connectors, scheduled tasks, or Claude Code on Bedrock, Google Cloud or Microsoft Foundry.

## FAQ

### Does Trek replace Claude Code?

No. Trek runs the Claude Code CLI that is installed on your computer.

### Do I need a Claude subscription to use Trek with Claude Code?

You need whatever Claude Code needs. Trek uses your existing Claude Code login and adds no charge.

### Is Trek made by Anthropic?

No. Trek is not affiliated with or endorsed by Anthropic.

## Sources

- Trek: https://github.com/dokyit/Trek (README, docs/DECISIONS.md, docs/PRIVACY.md, docs/MULTI-MACHINE.md)
- Claude desktop quickstart: https://code.claude.com/docs/en/desktop-quickstart
- Use Claude Code Desktop: https://code.claude.com/docs/en/desktop
