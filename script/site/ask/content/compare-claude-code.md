---
order: 1
link: "Trek vs the Claude desktop app and agent view"
who: "the Claude desktop app and agent view"
line: "Claude Code in Anthropic’s desktop app and agent view. Trek runs it beside other agents."
product: "Claude desktop app and agent view"
about: "Claude Code = https://code.claude.com/docs/en/overview"
agents: "Claude Code only"
platforms: "macOS, Windows, Linux (beta). Agent view in a terminal"
licence: "Claude Code all rights reserved. App licence not stated"
price: "A paid Claude plan. Pro is $20 a month"
date: "2026-12-04"
checked: "2026-12-16"
checked_version: "0.4.81"
title: "Trek vs Claude Code’s desktop app and agent view (2026)"
description: "Trek, the Claude desktop app and agent view compared on agents, price, worktrees and review. Facts from each product’s own pages, checked 16 December 2026."
slug: /compare/claude-code/
---

# Trek vs the Claude desktop app and agent view

The Claude desktop app has a Code tab that lists Claude Code sessions in a sidebar and runs several at once. Agent view, opened with `claude agents`, is a terminal screen in research preview that shows every background session and which ones need you.

Anthropic’s apps run only Claude, and the desktop app can also run it in Anthropic’s cloud. Trek, a free and open-source app, runs Claude Code on your computer, beside your other agents. If you run Claude Code in a terminal today, see [Trek vs cmux and tmux](/compare/cmux-tmux/).

## At a glance

| | Trek | The Claude desktop app and agent view |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [Claude sessions only. Other tools join as MCP servers](https://code.claude.com/docs/en/agents). [A model picker in each session](https://code.claude.com/docs/en/desktop#start-a-session) |
| Made by | Toby Dokyi, one developer | [Anthropic](https://github.com/anthropics/claude-code/blob/main/LICENSE.md) |
| Price | The desktop app is free, with no paid plan. The iPhone and iPad app is free too, with [optional Trek Plus](/support/#trek-plus) at $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once (US prices). Your agents’ own plans still apply | [A Pro, Max, Ultra, Team or Enterprise plan](https://code.claude.com/docs/en/desktop-quickstart). [Pro is $20 a month, or $17 a month billed yearly. The Free plan has no Claude Code](https://claude.com/pricing) |
| Licence | Open source, Apache-2.0 | [Claude Code is all rights reserved, under Anthropic’s terms](https://github.com/anthropics/claude-code/blob/main/LICENSE.md). The desktop app’s licence is not stated |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | The desktop app on [macOS 13 or later, Windows 10 or later, and Linux in beta on Ubuntu 22.04+ or Debian 12+](https://support.claude.com/en/articles/10065433-install-claude-desktop), with [x64 and ARM64 installers for Windows](https://code.claude.com/docs/en/desktop). [Agent view runs in a terminal](https://code.claude.com/docs/en/agent-view). [The Claude app for iOS and Android reaches cloud sessions, and sessions on your computer through Remote Control](https://code.claude.com/docs/en/mobile) |
| Account needed | No Trek account. Each agent uses its own login | [An Anthropic account on a paid plan](https://code.claude.com/docs/en/desktop-quickstart), or [Amazon Bedrock, Google Cloud’s Agent Platform, Microsoft Foundry or an LLM gateway](https://code.claude.com/docs/en/desktop#feature-comparison). [Cloud sessions need a claude.ai account](https://code.claude.com/docs/en/mobile) |
| Where agents run | Your computer, or another one running Trek | The desktop app runs sessions [locally, in Anthropic’s cloud, over SSH, or in WSL 2 on Windows](https://code.claude.com/docs/en/desktop#environment-configuration). [Cloud sessions continue with the app closed or the computer off](https://code.claude.com/docs/en/desktop#run-long-running-tasks-in-the-cloud). [Agent view’s sessions are local and stop if the machine shuts down](https://code.claude.com/docs/en/agent-view) |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | In the desktop app, [a Worktree switch per session, off by default, and a `.worktreeinclude` file that copies ignored files such as `.env`](https://code.claude.com/docs/en/desktop#run-a-session-in-its-own-worktree). [Agent view moves a session into its own worktree before it edits](https://code.claude.com/docs/en/agent-view#how-file-edits-are-isolated) |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [A diff view with line comments sent back to Claude](https://code.claude.com/docs/en/desktop#review-changes-with-diff-view) and [a code review card](https://code.claude.com/docs/en/desktop#review-your-code). Undo of a turn is not stated on its desktop pages. The CLI has [`/rewind`, which restores code and conversation](https://code.claude.com/docs/en/checkpointing) |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [In the desktop app, Create PR runs the GitHub CLI, then the pull request shows its CI checks, with Auto-fix and Merge when ready](https://code.claude.com/docs/en/desktop#monitor-pull-request-status). [Agent view sessions open a draft pull request when the task calls for one](https://code.claude.com/docs/en/agent-view#how-file-edits-are-isolated) |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [Agent view puts the sessions that need you at the top, and can notify you through the terminal](https://code.claude.com/docs/en/agent-view). The desktop app [notifies you when a session finishes a task](https://code.claude.com/docs/en/desktop#get-notified-when-a-session-finishes), and [when a Project’s thread needs your input](https://code.claude.com/docs/en/claude-projects) |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | [A terminal in local and SSH sessions](https://code.claude.com/docs/en/desktop#run-commands-in-the-terminal), [a browser pane Claude drives](https://code.claude.com/docs/en/desktop#preview-your-app), [a file pane that edits files in local sessions](https://code.claude.com/docs/en/desktop#open-and-edit-files), and [an iOS Simulator pane on macOS, in public beta](https://code.claude.com/docs/en/desktop-ios-simulator) |

## Where they are alike

Each runs several Claude Code sessions at once and shows which ones wait on you. In either, you get a diff of what the agent changed, with line comments that go back to it. Either one can put a session in its own git worktree. The desktop app and Trek each have a terminal, a browser the agent drives and an editor beside the chat. On a Mac with Xcode, each has an iOS Simulator, and computer use works on macOS and Windows in both.

## Where they differ

[Agent view is a terminal screen in the Claude Code CLI, in research preview](https://code.claude.com/docs/en/agent-view). It groups background sessions by state, puts the ones that need you at the top, and moves each session into its own worktree before it edits. Its sessions run on your machine and stop if it shuts down. The desktop app has its own sidebar of sessions, and [can show two in a split view](https://code.claude.com/docs/en/desktop#work-in-parallel-with-sessions).

Other tools reach a Claude Code session only as MCP servers. In Trek, Claude Code is one of the agent CLIs it drives, beside Codex, OpenCode, Droid and Cursor, with Gemini CLI and others from the ACP Registry. Each thread picks its own agent and model.

The desktop app can run a session in Anthropic’s cloud, where it keeps going with your computer off. It can also run one over SSH on a remote machine, or in WSL 2 on Windows. Trek has no cloud. Its agents run on machines you own, and one Trek can drive another.

[Computer use in the Code tab works on macOS 14 or later and on Windows, on Pro, Max and Ultra plans, and in public beta on Team and Enterprise](https://code.claude.com/docs/en/desktop#let-claude-use-your-computer). [Its iOS Simulator pane is in public beta](https://code.claude.com/docs/en/desktop-ios-simulator) and doesn’t need computer use. Trek offers [computer use](/features/computer-use/) to every agent it runs, on Linux X11 as well as macOS and Windows.

## What Claude Code does better

- [Cloud sessions](https://code.claude.com/docs/en/desktop#run-long-running-tasks-in-the-cloud), and [scheduled tasks that can run in Anthropic’s cloud](https://code.claude.com/docs/en/desktop-scheduled-tasks), keep going with the app closed or the computer off.
- [Projects, in public beta](https://code.claude.com/docs/en/claude-projects), where you hand Claude a stream of related tasks in one conversation and it runs them as parallel cloud sessions.
- [The Claude app on your phone, Android included](https://code.claude.com/docs/en/mobile) starts cloud sessions, follows Projects and drives a session on your computer through Remote Control. Trek’s phone app is for iPhone and iPad.
- [SSH sessions](https://code.claude.com/docs/en/desktop#ssh-sessions), where the desktop app installs Claude Code on the remote machine for you, and WSL 2 sessions on Windows.
- [Merge when ready](https://code.claude.com/docs/en/desktop#monitor-pull-request-status), which turns on GitHub’s auto-merge for a pull request.
- [Windows 10 as well as 11](https://support.claude.com/en/articles/10065433-install-claude-desktop), with [an ARM64 installer](https://code.claude.com/docs/en/desktop). Trek’s Windows build is for Windows 11 x64.
- [Agent view’s one-line summary for each session](https://code.claude.com/docs/en/agent-view#row-summaries), with [pull request labels coloured by CI and review status](https://code.claude.com/docs/en/agent-view#pull-request-status).
- Made and supported by Anthropic, and [the desktop app includes Claude Code](https://code.claude.com/docs/en/desktop-quickstart), so there is no CLI to install.

## What Trek does better

- Claude Code runs beside Codex, OpenCode, Droid, Cursor, GitHub Copilot and ACP agents such as Gemini CLI, and beside API keys and local models from Ollama or LM Studio. The desktop app and agent view run Claude sessions only.
- Two threads from different agents sit side by side, each with its own agent and model. [The desktop app’s split view pairs two Claude sessions](https://code.claude.com/docs/en/desktop#work-in-parallel-with-sessions).
- Claude Code can ask Codex to check its plan, or hand Codex a task, and the answer comes back to the thread ([delegation](/features/delegation/)). [In Claude Code, other tools join a session only as MCP servers](https://code.claude.com/docs/en/agents).
- Undo reaches any turn of any agent, and puts that turn’s files back in a git repository. [Claude Code’s CLI has `/rewind`](https://code.claude.com/docs/en/checkpointing), and its desktop pages don’t mention undo of a turn.
- Apache-2.0, where [Claude Code is all rights reserved](https://github.com/anthropics/claude-code/blob/main/LICENSE.md). Trek has no account and no server between you and Claude, and sends usage data to PostHog only with your yes ([what is sent](/privacy/)).

## FAQ

### Is agent view part of the Claude desktop app?

No, it belongs to the CLI. [It opens with `claude agents` in a terminal](https://code.claude.com/docs/en/agent-view), and [the desktop app has its own sidebar of sessions](https://code.claude.com/docs/en/desktop).

### Does Claude Code look the same in Trek?

No. Trek runs it through Claude Code’s stream-json protocol, so the CLI’s own key bindings and full-screen interface aren’t there.

### Do I need a Claude plan to use Claude Code in Trek?

You need what Claude Code needs. [Anthropic lists a Claude subscription, a Claude Console account or a supported cloud provider for the CLI](https://code.claude.com/docs/en/quickstart). Trek adds no charge.

### Is Trek made by Anthropic?

No. Trek is not affiliated with or endorsed by Anthropic.

## Sources

- Trek: https://github.com/dokyit/Trek
- Claude Code overview: https://code.claude.com/docs/en/overview
- Run work in parallel: https://code.claude.com/docs/en/agents
- Agent view: https://code.claude.com/docs/en/agent-view
- Use Claude Code Desktop: https://code.claude.com/docs/en/desktop
- Desktop quickstart: https://code.claude.com/docs/en/desktop-quickstart
- Desktop scheduled tasks: https://code.claude.com/docs/en/desktop-scheduled-tasks
- CLI quickstart: https://code.claude.com/docs/en/quickstart
- Claude pricing: https://claude.com/pricing
- Claude Code licence: https://github.com/anthropics/claude-code/blob/main/LICENSE.md
- Install Claude desktop: https://support.claude.com/en/articles/10065433-install-claude-desktop
- Mobile and accounts: https://code.claude.com/docs/en/mobile
- Checkpointing: https://code.claude.com/docs/en/checkpointing
- Projects: https://code.claude.com/docs/en/claude-projects
- iOS Simulator pane: https://code.claude.com/docs/en/desktop-ios-simulator
