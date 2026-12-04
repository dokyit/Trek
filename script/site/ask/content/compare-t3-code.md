---
title: "Trek vs T3 Code: two open-source homes for agents"
description: "Trek and T3 Code compared: agents, licence, platforms, accounts, review, undo and worktrees. Facts from each project's own pages, with sources."
slug: /compare/t3-code/
---

# Trek vs T3 Code

Trek and T3 Code are close neighbours. Both are free and open source, both run the coding agents already set up on your machine, and both use the subscriptions you have. They differ in how they are built and in where you can reach them from.

## At a glance

| | Trek | T3 Code |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Cursor, GitHub Copilot and more, any ACP agent, API keys and local models | Claude Code, Codex, Cursor, OpenCode, Grok Build, Antigravity, Kiro, Pi, Muse Code, fx, any ACP agent. Local models: no |
| Price | Free. Your agents' own plans still apply | Free. Its relay, T3 Connect, is free for up to 3 host machines |
| Source | Open source, Apache-2.0 | Open source, MIT |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (a preview) | macOS, Windows, Linux, a web app, iOS and Android apps |
| Account needed | No Trek account. Each agent uses its own login | Each agent's own login. A T3 Connect account for its relay. Your local network and Tailscale work too |
| Where agents run | On your computer, or on another computer of yours that runs Trek | Wherever its server runs: your computer, a server or a VPS |
| Review and undo | Changes per turn, keep or undo by hunk, undo any turn and files roll back | Turn and branch diffs with line comments. Edit from here rewinds the chat, and can revert files in worktree threads |
| Worktrees | Pick Local (the project folder) or New worktree (a branch of its own) when a thread starts | Run a thread in the project's checkout, or in a new worktree |
| Terminal, browser, editor | A real terminal, a Browser agents can drive, an editor | Terminals, a built-in browser agents can drive, and workspace files you can edit |

## Where they are alike

Both drive the agents you have installed, and neither resells tokens. Both give a thread its own worktree when you ask, show the diff, and commit, push and open a pull request from the app. Both let you change model in a thread. Both have a terminal and a browser that agents can drive beside the thread.

## Where they differ

T3 Code runs one server that several clients share: a desktop app, a web app, and phone apps in the App Store and Google Play. You can reach it over your local network, Tailscale or T3 Connect.

Trek is a native desktop app, built in Rust and GPUI and drawn on the GPU. An iPhone companion can be built from source, and any phone's browser can pair as a remote.

Trek's sidebar is an inbox. A thread that waits on an approval, a question or a plan goes to the top, with the reason in words.

Trek can run API keys and local models, such as Ollama and LM Studio, with its own tools behind the same approval gates. T3 Code's FAQ says it does not support local models.

In Trek, undoing a turn rolls the files back in the project folder or a worktree. T3 Code reverts files only in worktree threads.

## Pick Trek if

- You want to run local models or API keys next to your CLI agents.
- You want to undo a turn and have the files roll back, worktree or not.
- You want one inbox that puts the thread waiting on you on top.
- You want a native app built in Rust and GPUI.

## Pick T3 Code if

- You want finished phone apps from the App Store or Google Play today.
- You want to use your agents from a web browser, or run them on a server or VPS.
- You use an agent that its list names and Trek's does not, such as Kiro.
- You prefer the MIT licence.

## FAQ

### Are both free?

Yes. Both are free and open source. You pay only for the agent subscriptions you already have.

### Can I move from T3 Code to Trek?

Yes. Trek offers to bring over worktrees that T3 Code left on your computer, and shows what would come across first.

### Does either one sell model access?

No. Both use your own agent logins or API keys.

## Sources

- Trek: https://github.com/dokyit/Trek (README, docs/DECISIONS.md, docs/PARITY.md)
- T3 Code: https://t3.codes
- T3 Code README: https://github.com/pingdotgg/t3code
- T3 Code docs: https://github.com/pingdotgg/t3code/tree/main/docs/user (README.md, faq.md, remote-access.md, diffs.md, composer.md, terminal.md, browser.md, source-control.md)
