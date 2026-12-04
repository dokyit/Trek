---
title: "Trek vs Conductor: parallel coding agents compared"
description: "Trek and Conductor compared: agents, price, platforms, logins, review, undo and worktrees. Facts from each product's own pages, with sources."
slug: /compare/conductor/
---

# Trek vs Conductor

Conductor is a Mac app for running coding agents in parallel, each in its own workspace, and its site says its team is joining Meta. Trek is a free, open-source desktop app for Mac, Windows and Linux that runs coding agents side by side from one inbox.

## At a glance

| | Trek | Conductor |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Cursor, GitHub Copilot and more, any ACP agent, API keys and local models | Claude Code, Codex, Cursor, OpenCode, Muse Code, Antigravity |
| Price | Free. Your agents' own plans still apply | Free to use. Cloud workspaces need a Pro, Team or Enterprise plan. Prices: not stated on its site |
| Source | Open source, Apache-2.0 | Not stated on its site |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (a preview) | Mac, with an iOS app. Not on Windows or Linux yet |
| Account needed | No Trek account. Each agent uses its own login | A GitHub login and at least one agent. A Conductor account for local use: not stated on its site |
| Where agents run | On your computer, or on another computer of yours that runs Trek | On your Mac, or in cloud workspaces on its paid plans |
| Review and undo | Changes per turn, keep or undo by hunk, undo any turn and files roll back | A diff viewer with line comments, and revert by file. Checkpoints show what changed in each turn |
| Worktrees | Pick Local (the project folder) or New worktree (a branch of its own) when a thread starts | Every workspace is a separate checkout made with Git worktrees |
| Terminal, browser, editor | A real terminal, a Browser agents can drive, an editor | Terminal and browser tabs in each workspace, and a file editor |

## Where they are alike

Both run agents on your own computer with the logins you already have. Both keep work apart with Git worktrees. Both show the diff of what the agent changed. Both follow a pull request's checks and help you merge. Both have a terminal and a browser beside the chat.

## Where they differ

Conductor starts from the workspace. Each task gets its own workspace, branch, files, terminal and diff. In Trek a worktree is a choice you make for a thread, and a thread can also work in the project folder.

Conductor bundles Claude Code, Codex and OpenCode, and can use your own installs instead. Trek finds the CLIs you installed on your PATH and drives those.

Conductor runs on a Mac, with an iOS app and cloud workspaces that keep going with the app closed. Trek runs on Mac and Windows, with Linux as a preview, and can run threads on another of your computers that runs Trek.

Trek's sidebar is an inbox. A thread that waits on an approval, a question or a plan goes to the top, with the reason in words.

Conductor has a Checks tab that gathers Git status, CI checks, deployments, review comments and todos before a merge. Trek shows a pull request as a live card, with its checks, conflicts and merge.

## Pick Trek if

- You work on Windows or Linux, or on more than one of the three.
- You want an open-source app.
- You want agents Conductor does not list, such as Factory Droid, Qwen Code, Goose or Amp.
- You want to undo a whole turn and have its files roll back.

## Pick Conductor if

- You work on a Mac and want every task in its own workspace by default.
- You want agents bundled with the app, with nothing to install.
- You want cloud workspaces, or to share a workspace with teammates as you work.
- You want the Checks tab as one last pass before a merge.

## FAQ

### Can I move from Conductor to Trek?

Yes. Trek offers to bring over the worktrees Conductor left on your Mac, and shows what would come across first.

### Does Trek need an API key?

No. Trek uses the logins of the agent CLIs you have. API keys are an option.

### Does Trek run on Windows?

Yes, on Windows 11 x64. The Windows build is not Authenticode-signed yet, so SmartScreen asks once.

## Sources

- Trek: https://github.com/dokyit/Trek (README, docs/DECISIONS.md, docs/PARITY.md, docs/MULTI-MACHINE.md)
- Conductor: https://www.conductor.build/
- Conductor is joining Meta: https://www.conductor.build/announcement
- Install: https://www.conductor.build/docs/installation
- FAQ: https://www.conductor.build/docs/faq
- Harnesses: https://www.conductor.build/docs/reference/harnesses
- Cloud FAQ: https://www.conductor.build/docs/cloud/faq
- Isolated workspaces: https://www.conductor.build/docs/concepts/workspaces-and-branches
- Diff viewer: https://www.conductor.build/docs/reference/diff-viewer
- Review and merge: https://www.conductor.build/docs/guides/review-and-merge
- Checkpoints: https://www.conductor.build/docs/reference/checkpoints
- Checks: https://www.conductor.build/docs/reference/checks
- Changelog: https://www.conductor.build/changelog
