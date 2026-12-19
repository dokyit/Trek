---
order: 2
link: "Trek vs the Codex app"
who: "the Codex app"
line: "Codex in OpenAI’s ChatGPT desktop app. Trek runs Codex in the same inbox as Claude Code."
product: "Codex app (ChatGPT desktop)"
about: "Codex app = https://learn.chatgpt.com/docs/app"
agents: "Codex only"
platforms: "macOS 14 or later, Windows, Linux (preview)"
licence: "App not listed as open source. Codex CLI Apache-2.0"
price: "In every ChatGPT plan, Free included. Plus is $20 a month"
date: "2026-12-04"
checked: "2026-12-16"
checked_version: "0.4.81"
title: "Trek vs the Codex app: Codex in the ChatGPT desktop app (2026)"
description: "Trek and Codex in the ChatGPT desktop app compared on agents, price, worktrees and review. Facts from each product’s own pages, checked 16 December 2026."
slug: /compare/codex-app/
---

# Trek vs the Codex app

The Codex app [merged into the ChatGPT desktop app on 9 July 2026](https://learn.chatgpt.com/docs/whats-new), and OpenAI now documents Codex as one view of that app, beside ChatGPT. A Codex chat runs in your project folder, in a git worktree or in OpenAI’s cloud. In Trek, which is free and open source, Codex is one agent among several, each in a thread of its own.

## At a glance

| | Trek | Codex app |
| --- | --- | --- |
| Agents it runs | Claude Code, Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents such as Gemini CLI. Also models on an API key, and local models | [Codex, with a model and reasoning control for OpenAI’s models](https://learn.chatgpt.com/docs/models). Also [through Amazon Bedrock](https://learn.chatgpt.com/docs/amazon-bedrock) or [Google Cloud](https://learn.chatgpt.com/docs/enterprise/connect-to-vertex-ai), and [on a custom provider you add to its config file](https://learn.chatgpt.com/docs/config-file/config-advanced#custom-model-providers). [It imports settings and skills from Claude Code, Claude Cowork and Cursor](https://learn.chatgpt.com/docs/import) |
| Made by | Toby Dokyi, one developer | [OpenAI](https://learn.chatgpt.com/docs/glossary) |
| Price | The desktop app is free, with no paid plan. The iPhone and iPad app is free too, with [optional Trek Plus](/support/#trek-plus) at $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once (US prices). Your agents’ own plans still apply | [Included in ChatGPT Free, Go, Plus, Pro, Business, Edu and Enterprise. Free and Go get GPT-6 Luna, subject to rollout. Plus is $20 a month. Go is $8 a month, and Pro starts at $100 a month. An API key is billed at API prices](https://learn.chatgpt.com/docs/pricing) |
| Licence | Open source, Apache-2.0 | [The Codex CLI is open source](https://learn.chatgpt.com/docs/open-source), [under Apache-2.0](https://github.com/openai/codex). [The desktop app isn’t in OpenAI’s list of open-source parts](https://learn.chatgpt.com/docs/open-source) |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (preview). An iPhone and iPad app | [macOS, Windows and Linux](https://learn.chatgpt.com/docs/quickstart). [macOS 14 or later](https://help.openai.com/en/articles/9275200-downloading-the-chatgpt-macos-app). [Windows from the Microsoft Store](https://learn.chatgpt.com/docs/windows/windows-app). [Linux in preview, on Ubuntu, Debian, Fedora and Arch](https://learn.chatgpt.com/docs/linux/linux-app). [The ChatGPT app for iOS and Android opens Codex chats on a connected Mac or Windows computer](https://learn.chatgpt.com/docs/remote-connections) |
| Account needed | No Trek account. Each agent uses its own login | [A ChatGPT account, or an OpenAI API key for local work. Codex cloud needs a ChatGPT sign-in](https://learn.chatgpt.com/docs/auth) |
| Where agents run | Your computer, or another one running Trek | [In your project folder, in a git worktree, or in the cloud](https://learn.chatgpt.com/docs/environments/modes), where [a task can keep working while your computer is asleep](https://learn.chatgpt.com/docs/cloud). Also [on an SSH host](https://learn.chatgpt.com/docs/remote-connections) and [in WSL2 on Windows](https://learn.chatgpt.com/docs/windows/windows-app) |
| Worktrees | [Local or a new worktree, per thread](/features/worktrees/). Copies in ignored `.env` and `.env.local` | [A Worktree choice under the composer, with no branch until you create one, `.worktreeinclude` for ignored files, and Hand off to move a chat to Local](https://learn.chatgpt.com/docs/environments/git-worktrees). [Setup scripts per OS run when a worktree is made](https://learn.chatgpt.com/docs/environments/local-environment) |
| Review and undo | Each turn’s diff, with line comments to the agent. Undo any turn. In a git repo, its file changes are undone too | [A review pane with a Last turn view and line comments. Stage or revert the whole diff, a file or a hunk](https://learn.chatgpt.com/docs/code-review?surface=app). Undo of an earlier turn is not stated on its site |
| Pull requests | Commit and push. Open a pull request or merge from a worktree thread. A card follows its checks | [Commit, push and create a pull request without leaving the app](https://learn.chatgpt.com/docs/environments/local-environment). [An inbox of pull requests, and a Fix button that attaches failing checks to the chat](https://learn.chatgpt.com/docs/code-review?surface=app) |
| Waiting on you | [One inbox](/features/inbox/), each row saying what it needs | [An Activity view of chats that are unread, running or waiting for you, and notifications for permission and question prompts](https://learn.chatgpt.com/docs/notifications) |
| Terminal, browser, editor | A terminal, an editor and a [browser agents can drive](/features/browser/) | [A terminal per chat](https://learn.chatgpt.com/docs/integrated-terminal), [a built-in browser Codex can operate through computer use](https://learn.chatgpt.com/docs/browser), [previews of the files it makes](https://learn.chatgpt.com/docs/artifacts-viewer), and [editing of Markdown and code](https://learn.chatgpt.com/docs/changelog) |

## Where they are alike

Codex runs with the sign-in you already have in either app. Each shows what changed and takes line comments back to the agent. In both, git worktrees keep one piece of work apart from another. Each has a terminal and a browser beside the chat, and each offers computer use on macOS and Windows, which for Codex is [in supported regions](https://learn.chatgpt.com/docs/computer-use).

## Where they differ

The Codex app runs Codex. Other agents come in only as an import of their setup. Trek drives Codex alongside Claude Code, OpenCode, Droid and Cursor. Gemini CLI and other agents come from the ACP Registry, and Trek installs those itself.

Codex can also work away from your computer, in OpenAI’s cloud or on an SSH host. Trek’s agents run only on computers you own, and a second computer needs Trek on it too.

Codex is one view in a larger app, with ChatGPT beside it, and [its history stays apart from ChatGPT history](https://help.openai.com/en/articles/20001276-moving-to-the-new-chatgpt-desktop-app).

## What the Codex app does better

- [Cloud tasks, each in its own workspace, that keep working while your computer is asleep](https://learn.chatgpt.com/docs/cloud).
- [SSH hosts, and Hand off, which moves a chat and its git state between your computer and a connected host](https://learn.chatgpt.com/docs/remote-connections).
- [Setup scripts per OS that run when a worktree is made](https://learn.chatgpt.com/docs/environments/local-environment), and [a snapshot before a managed worktree is deleted](https://learn.chatgpt.com/docs/environments/git-worktrees#worktree-cleanup).
- [Pull requests in the app, with an inbox of reviews assigned to you or your team](https://learn.chatgpt.com/docs/code-review?surface=app).
- [Previews of documents, spreadsheets, PDFs and HTML beside the code](https://learn.chatgpt.com/docs/artifacts-viewer), and [scheduled tasks that can run in their own worktree](https://learn.chatgpt.com/docs/automations).
- [The ChatGPT app for iOS and Android starts and continues Codex chats on a connected Mac or Windows computer](https://learn.chatgpt.com/docs/remote-connections). Trek’s phone app is for iPhone and iPad.
- [It comes with every ChatGPT plan, Free included, subject to rollout](https://learn.chatgpt.com/docs/pricing), and is made and supported by OpenAI.

## What Trek does better

- Besides Codex, it runs Claude Code, OpenCode, Droid, Cursor and GitHub Copilot, ACP agents such as Gemini CLI, API keys, and local models in Ollama or LM Studio. The Codex app runs one agent, Codex, and takes [other providers through its config file](https://learn.chatgpt.com/docs/config-file/config-advanced#custom-model-providers).
- Trek runs on macOS 13. [The ChatGPT macOS app needs macOS 14](https://help.openai.com/en/articles/9275200-downloading-the-chatgpt-macos-app).
- Claude Code can review a Codex plan before Codex acts on it ([delegation](/features/delegation/)). [Other agents reach the Codex app only as an import of their settings and skills](https://learn.chatgpt.com/docs/import).
- Codex waits in the same [inbox](/features/inbox/) as Claude Code and your other agents. [The Activity view in the Codex app covers the app’s own chats](https://learn.chatgpt.com/docs/notifications).
- Any earlier turn can be undone, files included when the project is a git repository. [Codex’s review pane reverts the current diff, a file or a hunk](https://learn.chatgpt.com/docs/code-review?surface=app#staging-and-reverting-files).
- Trek’s code is open under Apache-2.0, while [OpenAI’s list of open-source parts leaves out the desktop app](https://learn.chatgpt.com/docs/open-source). Nothing you type passes through a Trek server, and usage data goes to PostHog only if you agree ([what is sent](/privacy/)).

## FAQ

### Is the old ChatGPT desktop app still available?

Yes. [OpenAI now calls it ChatGPT Classic](https://help.openai.com/en/articles/20001276-moving-to-the-new-chatgpt-desktop-app). It still gets model updates, bug fixes and security patches, but new agent features may come only to the new app.

### Does Trek need the Codex app?

No. Trek needs the Codex CLI, installed and signed in.

### Does Trek use my ChatGPT plan?

Yes, through the Codex CLI and its own sign-in, as in a terminal. Trek adds no charge.

### Is Trek made by OpenAI?

No. Trek is not affiliated with or endorsed by OpenAI.

## Sources

- Trek: https://github.com/dokyit/Trek
- ChatGPT desktop app: https://learn.chatgpt.com/docs/app
- What’s new: https://learn.chatgpt.com/docs/whats-new
- Moving to the new ChatGPT desktop app: https://help.openai.com/en/articles/20001276-moving-to-the-new-chatgpt-desktop-app
- Glossary: https://learn.chatgpt.com/docs/glossary
- Quickstart: https://learn.chatgpt.com/docs/quickstart
- Models: https://learn.chatgpt.com/docs/models
- Amazon Bedrock: https://learn.chatgpt.com/docs/amazon-bedrock
- Import: https://learn.chatgpt.com/docs/import
- Pricing: https://learn.chatgpt.com/docs/pricing
- Open source: https://learn.chatgpt.com/docs/open-source
- Codex on GitHub: https://github.com/openai/codex
- macOS app requirements: https://help.openai.com/en/articles/9275200-downloading-the-chatgpt-macos-app
- Windows app: https://learn.chatgpt.com/docs/windows/windows-app
- Linux app: https://learn.chatgpt.com/docs/linux/linux-app
- Sign-in: https://learn.chatgpt.com/docs/auth
- Local, Worktree and Cloud: https://learn.chatgpt.com/docs/environments/modes
- Codex Cloud: https://learn.chatgpt.com/docs/cloud
- Remote connections: https://learn.chatgpt.com/docs/remote-connections
- Git worktrees: https://learn.chatgpt.com/docs/environments/git-worktrees
- Local environments: https://learn.chatgpt.com/docs/environments/local-environment
- Review pane: https://learn.chatgpt.com/docs/code-review?surface=app
- Notifications: https://learn.chatgpt.com/docs/notifications
- Integrated terminal: https://learn.chatgpt.com/docs/integrated-terminal
- Browser: https://learn.chatgpt.com/docs/browser
- Computer use: https://learn.chatgpt.com/docs/computer-use
- Scheduled tasks: https://learn.chatgpt.com/docs/automations
- Work with files: https://learn.chatgpt.com/docs/artifacts-viewer
- Changelog: https://learn.chatgpt.com/docs/changelog
- Google Cloud Vertex AI: https://learn.chatgpt.com/docs/enterprise/connect-to-vertex-ai
- Advanced configuration: https://learn.chatgpt.com/docs/config-file/config-advanced
