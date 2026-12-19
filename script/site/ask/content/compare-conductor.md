---
order: 3
link: "Trek vs Conductor"
who: "Conductor"
line: "A Mac app from Meta with a workspace per task. Trek runs on Mac and Windows, with Linux in preview."
product: "Conductor"
about: "Conductor = https://www.conductor.build/"
agents: "Claude Code, Codex, Cursor, OpenCode, Muse Code, Antigravity"
platforms: "macOS, with an iOS app"
licence: "Proprietary"
price: "Free. Cloud workspaces on paid plans"
date: "2026-12-03"
checked: "2026-12-16"
checked_version: "0.4.81"
title: "Trek vs Conductor: parallel coding agents compared (2026)"
description: "How Trek and Conductor differ in agents, platforms, licence, price, worktrees and review. Facts from each product’s own pages, checked 16 December 2026."
slug: /compare/conductor/
---

# Trek vs Conductor

Conductor is a Mac app that runs coding agents in parallel, each task in its own workspace, with paid cloud workspaces that keep going with the app closed. Its team [joined Meta in November 2026](https://www.conductor.build/changelog/0.93.0-conductor-is-joining-meta) and says it is still building Conductor. Trek is open source, runs on Windows too, and gives a worktree only to the threads you choose.

## At a glance

| | Trek | Conductor |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [Claude Code, Codex, Cursor, OpenCode, Muse Code and Antigravity](https://www.conductor.build/docs/reference/harnesses). Other CLIs in an [experimental terminal mode](https://www.conductor.build/docs/reference/big-terminal-mode) |
| Made by | Toby Dokyi, one developer | [Meta. Its site’s footer reads “Conductor from Meta”](https://www.conductor.build/announcement). [Conductor’s team joined Meta in November 2026](https://www.conductor.build/changelog/0.93.0-conductor-is-joining-meta) |
| Price | The desktop app is free, with no paid plan. The iPhone and iPad app is free too, with [optional Trek Plus](/support/#trek-plus) at $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once (US prices). Your agents’ own plans still apply | [Free to use](https://www.conductor.build/docs/reference/harnesses). [Cloud workspaces need a Pro, Teams or Enterprise plan](https://www.conductor.build/docs/cloud/faq). Prices aren’t on its site. Its cloud FAQ says cloud workspaces cost nothing extra for now |
| Licence | Open source, Apache-2.0 | [Proprietary](https://www.conductor.build/terms), no public source |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | [macOS only, not Windows or Linux yet](https://www.conductor.build/docs/installation). An [iOS app](https://www.conductor.build/changelog/0.90.0-conductor-for-ios) |
| Account needed | No Trek account. Each agent uses its own login | [GitHub and at least one agent provider](https://www.conductor.build/docs/installation). A [Conductor account for cloud and Remote Control](https://www.conductor.build/docs/reference/remote-control) |
| Where agents run | Your computer, or another one running Trek | On your Mac, or in [cloud workspaces that keep running with the app closed](https://www.conductor.build/docs/cloud/faq) |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | [A git worktree on its own branch for each workspace](https://www.conductor.build/docs/concepts/git-worktrees), with [setup scripts](https://www.conductor.build/docs/configure-your-project), [files to copy](https://www.conductor.build/docs/reference/files-to-copy) and [a port range per workspace](https://www.conductor.build/docs/reference/environment-variables) |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [A diff viewer with line comments, and revert by file](https://www.conductor.build/docs/guides/review-and-merge). [Checkpoints show what changed in each turn](https://www.conductor.build/docs/reference/checkpoints). Since 4 December [“Reset chat” is gone, and a chat can be forked from any turn](https://www.conductor.build/changelog/0.104.0-free-muse-ember-1-1-through-conductor) |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [Ship it, in a local workspace: the agent opens the pull request, fixes CI failures and conflicts, and merges it when it’s ready. Cloud workspaces have Create PR](https://www.conductor.build/docs/guides/review-and-merge). [A Checks tab with CI, deployments, review threads and todos before a merge](https://www.conductor.build/docs/reference/checks) |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [A needs-input state in the sidebar](https://www.conductor.build/docs/troubleshooting/issues) and [a macOS notification for tool permission](https://www.conductor.build/changelog/0.45.0-file-previews-codex-personalities) |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | [Terminal and browser tabs in each workspace](https://www.conductor.build/changelog/0.95.0-agents-that-manage-your-local-workspaces), and a file editor |

## Where they are alike

Agents run on your own computer in either app, with the logins you already have, and [neither resells model usage](https://www.conductor.build/docs/reference/harnesses). Each keeps parallel work apart with git worktrees. You can see what an agent changed, send line comments back to it, and follow a pull request’s checks before a merge in both. Each has a terminal and a browser beside the chat, and [can show an iOS Simulator](https://www.conductor.build/changelog/0.105.0-gpt-6-3-astra) on a Mac.

## Where they differ

In Conductor each task gets a workspace with its own worktree, branch, terminal and diff, set up by a script you write once. A Trek thread works in the project folder unless you start it in a new worktree.

[Conductor bundles Claude Code, Codex, OpenCode and Muse Code. Antigravity installs from its settings, and Cursor runs through the Cursor API](https://www.conductor.build/docs/reference/harnesses). [It can use your own Claude Code or Codex instead](https://www.conductor.build/docs/troubleshooting/issues). Trek starts the agent CLIs you have, and also runs API keys and local models.

Trek has no cloud workspaces, and its desktop app has no paid plan. Both have an iOS app. Trek’s is free with one computer, and [optional Trek Plus](/support/#trek-plus) adds more computers and phone features. [Conductor alternatives](/guides/conductor-alternatives/) sets both phone apps beside those of Pane, Paseo, T3 Code and Orca.

## What Conductor does better

- [A setup script](https://www.conductor.build/docs/configure-your-project) and [its own range of 10 ports](https://www.conductor.build/docs/reference/environment-variables) for each local workspace.
- [Cloud workspaces that keep running with the app closed, and that teammates can share, on its paid plans](https://www.conductor.build/docs/cloud/faq).
- [An iOS app](https://www.conductor.build/changelog/0.90.0-conductor-for-ios) for cloud workspaces, and for [the local workspaces on your Mac through Remote Control, which it calls experimental](https://www.conductor.build/docs/reference/remote-control).
- [A Checks tab](https://www.conductor.build/docs/reference/checks) that gathers CI, deployments, review threads and todos before a merge, and [stacked pull requests](https://www.conductor.build/changelog/0.80.0-stacks).
- [Ship it](https://www.conductor.build/docs/guides/review-and-merge), one button that has the agent open the pull request, fix its CI failures and conflicts, and merge it.
- [Several repositories in one local workspace, on for everyone since 0.103.0 on 3 December 2026](https://www.conductor.build/changelog/0.103.0-antigravity-in-conductor).
- [Muse Ember 1.1 at no charge in local workspaces, without a Meta subscription or API key](https://www.conductor.build/changelog/0.104.0-free-muse-ember-1-1-through-conductor).

## What Trek does better

- It runs on Windows as well as macOS, with Linux in preview. [Conductor’s desktop app runs only on macOS](https://www.conductor.build/docs/installation).
- It is open source under Apache-2.0. [Conductor is proprietary](https://www.conductor.build/terms), with no public source.
- It runs Droid, and ACP agents such as Gemini CLI, Qwen Code and Goose, as chats. Conductor runs other CLIs only in [an experimental terminal mode](https://www.conductor.build/docs/reference/big-terminal-mode).
- Models on your own API key run in it, and so do local ones from Ollama or LM Studio. [In Conductor, each model runs inside one of its six agent harnesses](https://www.conductor.build/docs/reference/harnesses).
- Waiting threads from every agent rise to the top of one [inbox](/features/inbox/). [Conductor marks those sessions in its sidebar](https://www.conductor.build/docs/troubleshooting/issues).
- Any agent can use other apps on your computer through [computer use](/features/computer-use/). Conductor’s pages describe [a remote desktop only in its cloud workspaces](https://www.conductor.build/changelog/0.84.0-edit-files-directly-in-diffs).

## FAQ

### Is Conductor still being developed?

Yes, by its own account. [Its 4 November changelog](https://www.conductor.build/changelog/0.93.0-conductor-is-joining-meta) first planned to make Conductor Cloud read-only on 13 November and shut it on 20 November. That plan is now struck through, and [a post on 13 November](https://www.conductor.build/changelog/0.94.2-conductor-is-back) says Conductor isn’t shutting down. [Its latest release was 0.105.0, on 11 December 2026](https://www.conductor.build/changelog/0.105.0-gpt-6-3-astra).

### Can I move from Conductor to Trek?

Yes. Settings › Import Threads brings the worktrees Conductor left on your Mac into Trek as threads, with their agent sessions. It leaves them where they are, so Conductor keeps working ([how it works](/features/worktrees/)).

### Where does Conductor keep my chats?

[Its cloud FAQ says](https://www.conductor.build/docs/cloud/faq) local sessions send messages straight to your model provider, while chat messages from cloud workspaces are stored on Conductor’s servers. Trek has no server of its own for your prompts or code to pass through.

## Sources

- Trek: https://github.com/dokyit/Trek
- Conductor: https://www.conductor.build/
- Conductor is joining Meta: https://www.conductor.build/announcement
- 0.93.0, Conductor is joining Meta: https://www.conductor.build/changelog/0.93.0-conductor-is-joining-meta
- Conductor is back: https://www.conductor.build/changelog/0.94.2-conductor-is-back
- Terms (licence): https://www.conductor.build/terms
- Install: https://www.conductor.build/docs/installation
- FAQ: https://www.conductor.build/docs/faq
- Harnesses: https://www.conductor.build/docs/reference/harnesses
- Big Terminal Mode: https://www.conductor.build/docs/reference/big-terminal-mode
- Cloud FAQ: https://www.conductor.build/docs/cloud/faq
- Git worktrees: https://www.conductor.build/docs/concepts/git-worktrees
- Files to copy: https://www.conductor.build/docs/reference/files-to-copy
- Environment variables: https://www.conductor.build/docs/reference/environment-variables
- Review and merge: https://www.conductor.build/docs/guides/review-and-merge
- Checkpoints: https://www.conductor.build/docs/reference/checkpoints
- Checks: https://www.conductor.build/docs/reference/checks
- Stacks: https://www.conductor.build/changelog/0.80.0-stacks
- Remote Control: https://www.conductor.build/docs/reference/remote-control
- Changelog: https://www.conductor.build/changelog
- Configure your project: https://www.conductor.build/docs/configure-your-project
- Conductor for iOS: https://www.conductor.build/changelog/0.90.0-conductor-for-ios
- Troubleshooting: https://www.conductor.build/docs/troubleshooting/issues
- File previews and Codex personalities: https://www.conductor.build/changelog/0.45.0-file-previews-codex-personalities
- Agents that manage your local workspaces: https://www.conductor.build/changelog/0.95.0-agents-that-manage-your-local-workspaces
- 0.103.0, multi-repo projects for everyone: https://www.conductor.build/changelog/0.103.0-antigravity-in-conductor
- 0.104.0, free Muse Ember, and Reset chat removed: https://www.conductor.build/changelog/0.104.0-free-muse-ember-1-1-through-conductor
- 0.105.0, the latest release, with a Simulator fix: https://www.conductor.build/changelog/0.105.0-gpt-6-3-astra
- Edit files directly in diffs, and cloud desktops: https://www.conductor.build/changelog/0.84.0-edit-files-directly-in-diffs
