---
title: "Trek vs Codex app: one agent or all of them"
description: "Trek and OpenAI's Codex app compared: agents, price, platforms, accounts, review, undo and worktrees. Facts from each product's own pages."
slug: /compare/codex-app/
---

# Trek vs Codex app

OpenAI's Codex app is the desktop home for Codex, and OpenAI's documentation now describes it as part of the ChatGPT desktop app. Trek is a free, open-source desktop app that runs Codex next to Claude Code and other agents from one inbox. Trek drives the Codex CLI, so the two can sit on the same computer.

## At a glance

| | Trek | Codex app |
| --- | --- | --- |
| Agents it runs | Codex, Claude Code, OpenCode, Cursor, GitHub Copilot and more, any ACP agent, API keys and local models | Codex |
| Price | Free. Your agents' own plans still apply | Included in ChatGPT Free, Go, Plus, Pro, Business, Edu and Enterprise plans |
| Source | Open source, Apache-2.0 | The Codex CLI and SDK are open source. The desktop app is not listed as open source |
| Platforms | macOS 13 or later, Windows 11 x64, Linux (a preview) | macOS, Windows, Linux (a preview) |
| Account needed | No Trek account. Each agent uses its own login | A ChatGPT account |
| Where agents run | On your computer, or on another computer of yours that runs Trek | Local, in a worktree, or in a cloud environment |
| Review and undo | Changes per turn, keep or undo by hunk, undo any turn and files roll back | A review pane with line comments. Stage or revert the whole diff, a file or a hunk |
| Worktrees | Pick Local (the project folder) or New worktree (a branch of its own) when a thread starts | Local or Worktree, with a Hand off button between them |
| Terminal, browser, editor | A real terminal, a Browser agents can drive, an editor | A terminal per chat, a built-in browser, and previews of the files it makes. A code editor: not stated on its site |

## Where they are alike

Both run Codex with the sign-in you already have. Both show what changed in each piece of work. Both use Git worktrees to keep one piece of work apart from another. Both have a terminal and a browser, and both offer computer use.

## Where they differ

Trek runs many agents in one window. It drives each vendor's own CLI, and it never reads or stores those credentials. The Codex app runs Codex.

Trek's sidebar is an inbox. A thread that waits on an approval, a question or a plan goes to the top, with the reason in words.

The Codex app can send work to OpenAI's cloud environments. Trek runs agents on your computer, or on another of your computers that runs Trek.

The Codex app has scheduled tasks and a phone app. It is also one part of a larger app, with ChatGPT beside it.

In Trek, one agent can ask another for a second opinion, so Claude Code can review a Codex plan and back.

## Pick Trek if

- You use Codex and at least one other agent.
- You want two threads from different agents side by side in one window.
- You want an open-source app with no account of its own.
- You want to run API keys or local models next to your subscription agents.

## Pick the Codex app if

- Codex is the only agent you use.
- You want cloud environments, or scheduled tasks from OpenAI.
- You want the app made and supported by OpenAI, with ChatGPT in the same window.
- You want to hand a chat between your checkout and a worktree with one button.

## FAQ

### Does Trek need the Codex app?

No. Trek needs the Codex CLI, installed and signed in.

### Does Trek use my ChatGPT plan?

Yes, through the Codex CLI, as it works in a terminal. Trek never reads or stores that login.

### Is Trek made by OpenAI?

No. Trek is not affiliated with or endorsed by OpenAI.

## Sources

- Trek: https://github.com/dokyit/Trek (README, docs/DECISIONS.md, docs/PRIVACY.md, docs/MULTI-MACHINE.md)
- ChatGPT desktop app: https://learn.chatgpt.com/docs/app
- Pricing: https://learn.chatgpt.com/docs/pricing
- Git worktrees: https://learn.chatgpt.com/docs/environments/git-worktrees
- Review pane: https://learn.chatgpt.com/docs/code-review?surface=app
- Integrated terminal: https://learn.chatgpt.com/docs/integrated-terminal
- Browser: https://learn.chatgpt.com/docs/browser
- Work with files: https://learn.chatgpt.com/docs/artifacts-viewer
- Codex Cloud: https://learn.chatgpt.com/docs/cloud
- Features: https://learn.chatgpt.com/docs/features
- Open source: https://learn.chatgpt.com/docs/open-source
- Windows app: https://learn.chatgpt.com/docs/windows/windows-app
- Linux app: https://learn.chatgpt.com/docs/linux/linux-app
