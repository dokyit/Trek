<div align="center">

<img src="docs/assets/trek-icon.png" width="112" height="112" alt="Trek app icon">

<h1>Trek ADE</h1>

<p><b>Every agent. One trail.</b></p>

<p>Run Claude Code and Codex in parallel, each in its own git worktree if you choose.<br>
An open-source alternative to Conductor that also runs on Windows, and on Linux as a preview.</p>

<p>Trek ADE is a free native desktop app that runs your coding agents from one inbox: Claude Code, Codex, OpenCode, Cursor, Copilot, API and local models. It runs on macOS, Windows and Linux (a preview), with an iPhone companion and a remote for an Android phone’s browser.</p>

<p>
  <a href="https://github.com/dokyit/Trek/releases/latest"><img src="https://img.shields.io/github/v/release/dokyit/Trek?label=release&color=EE5A24" alt="Latest release"></a>
  <a href="https://github.com/dokyit/Trek/actions/workflows/ci.yml"><img src="https://github.com/dokyit/Trek/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="License: Apache-2.0"></a>
  <img src="https://img.shields.io/badge/platforms-macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-555" alt="Platforms: macOS, Windows, Linux">
</p>

<p>
  <a href="https://github.com/dokyit/Trek/releases/latest"><img src="docs/assets/buttons/download-macos.png" width="236" height="56" alt="Download for macOS"></a>
  &nbsp;
  <a href="https://github.com/dokyit/Trek/releases/latest/download/Trek-Setup-x86_64.exe"><img src="docs/assets/buttons/download-windows.png" width="250" height="56" alt="Download for Windows"></a>
</p>

<sub><a href="https://trekdesktop.com">trekdesktop.com</a> · <a href="https://github.com/dokyit/Trek/releases">All releases</a> · <a href="#install">Install notes</a> · <a href="#build-from-source">Build from source</a></sub>

</div>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/mac/hero-night.png">
  <img src="docs/assets/screenshots/mac/hero-paper.png" alt="Trek on macOS: a plan waiting for approval, with threads that need you in the sidebar">
</picture>

## Platforms

<table>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/assets/icons/platforms/macos.svg" width="24" height="24" align="top" alt="">&nbsp; <b>macOS</b>
      <br><sub>13 or later · Apple silicon and Intel</sub>
      <br><br>
      <sub>Menu bar icon, Dock badge, notifications, the iOS Simulator beside a thread, computer use in the background.</sub>
    </td>
    <td width="33%" valign="top">
      <img src="docs/assets/icons/platforms/windows.svg" width="24" height="24" align="top" alt="">&nbsp; <b>Windows</b>
      <br><sub>11 · x64 (Arm through emulation)</sub>
      <br><br>
      <sub>Tray icon, taskbar badge, toasts, on-device dictation. Every command is in the palette (Ctrl+K).</sub>
    </td>
    <td width="33%" valign="top">
      <img src="docs/assets/icons/platforms/linux.svg" width="24" height="24" align="top" alt="">&nbsp; <b>Linux</b> &nbsp;<sub>preview</sub>
      <br><sub>Ubuntu 22.04+, Debian 12, Fedora 36+, Chromebooks · x86_64 and Arm</sub>
      <br><br>
      <sub>AppImage or <code>.deb</code>, a tray icon where the desktop shows one, keys in your keyring.</sub>
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/mac/platform-night.png">
        <img src="docs/assets/screenshots/mac/platform-paper.png" alt="Trek on macOS: a plan waiting for approval, an example thread">
      </picture>
    </td>
    <td width="33%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/windows/platform-night.png">
        <img src="docs/assets/screenshots/windows/platform-paper.png" alt="Trek on Windows: the same example thread, with Windows' caption buttons">
      </picture>
    </td>
    <td width="33%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/linux/platform-night.png">
        <img src="docs/assets/screenshots/linux/platform-paper.png" alt="Trek on Linux: the same example thread">
      </picture>
    </td>
  </tr>
</table>

<sub>The same app on each: what differs is in <a href="#install">Install</a>, and every feature, platform by platform, in <a href="docs/PARITY.md">docs/PARITY.md</a>.</sub>

<table>
  <tr>
    <td colspan="3">
      <img src="docs/assets/icons/platforms/iphone.svg" width="24" height="24" align="top" alt="">&nbsp; <b>iPhone and iPad</b> &nbsp;<sub>iOS 26 · SwiftUI</sub>
      <br>
      <sub>The agents keep running on your computer; the phone is the inbox and the remote. Every thread and its status, approvals, questions and plans, steering, Notes and dictation, with a Live Activity on the Lock Screen while a thread works. A sub-agent opens to its own work, where you can stop it or message it. It matches your Mac’s look. <a href="https://apps.apple.com/app/trek-coding-agent-inbox/id6844135022">Get it on the App Store</a>: free with one computer, and optional Trek Plus adds more (<a href="#iphone">what, and the price</a>). On Android, the phone’s browser pairs from the same Settings page and gets the same remote at <a href="https://trekdesktop.com/remote/">trekdesktop.com/remote</a>, connected straight to your computer (<a href="docs/MOBILE.md#the-web-remote-siteremote">docs/MOBILE.md</a>). The web remote is for Android until Trek is on Google Play: an iPhone or iPad opening it is pointed to Trek for iPhone.</sub>
    </td>
  </tr>
  <tr>
    <td width="33%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/iphone/threads-dark.png">
        <img src="docs/assets/screenshots/iphone/threads-light.png" width="250" alt="Trek for iPhone: every thread and its status">
      </picture>
      <br><sub>Threads</sub>
    </td>
    <td width="33%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/iphone/approval-dark.png">
        <img src="docs/assets/screenshots/iphone/approval-light.png" width="250" alt="Trek for iPhone: answering an approval">
      </picture>
      <br><sub>Approvals</sub>
    </td>
    <td width="33%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/iphone/basecamp-dark.png">
        <img src="docs/assets/screenshots/iphone/basecamp-light.png" width="250" alt="Trek for iPhone: Basecamp, what needs you today">
      </picture>
      <br><sub>Basecamp</sub>
    </td>
  </tr>
</table>

## Features

<p align="center">
  <img src="docs/assets/screenshots/mac/inbox-loop.gif" width="800" alt="A thread stops to ask to run ./scripts/migrate.sh, waits in the Inbox, is allowed and finishes, while two other threads finish beside it">
  <br>
  <sub>One stops to ask and waits in the Inbox; once you allow it, it gets back to work. Staged threads.</sub>
</p>

<table>
  <tr><th colspan="4" align="left">Agents and models</th></tr>
  <tr>
    <td width="25%" valign="top"><img src="docs/assets/icons/features/bot.svg" width="22" height="22" alt=""><br><b>Your CLI agents</b><br><sub>With the logins you already have</sub></td>
    <td width="25%" valign="top"><img src="docs/assets/icons/features/key-round.svg" width="22" height="22" alt=""><br><b>API and local models</b><br><sub>Keys in the system keychain</sub></td>
    <td width="25%" valign="top"><img src="docs/assets/icons/features/messages-square.svg" width="22" height="22" alt=""><br><b>Agents consult agents</b><br><sub>Codex reviews Claude's plan, and back</sub></td>
    <td width="25%" valign="top"><img src="docs/assets/icons/features/shield-check.svg" width="22" height="22" alt=""><br><b>You stay in charge</b><br><sub>Four hand-holding levels, plus Plan mode</sub></td>
  </tr>
  <tr><th colspan="4" align="left">Inbox and threads</th></tr>
  <tr>
    <td valign="top"><img src="docs/assets/icons/features/inbox.svg" width="22" height="22" alt=""><br><b>One inbox</b><br><sub>What waits on you, on top</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/search.svg" width="22" height="22" alt=""><br><b>Search everything</b><br><sub>Full-text search and a ⌘K palette</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/undo-2.svg" width="22" height="22" alt=""><br><b>Undo any turn</b><br><sub>Edit, retry or fork. In git, files go back too</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/download.svg" width="22" height="22" alt=""><br><b>Bring your history</b><br><sub>Imports Claude Code, Codex and OpenCode</sub></td>
  </tr>
  <tr>
    <td valign="top"><img src="docs/assets/icons/features/columns-2.svg" width="22" height="22" alt=""><br><b>Split view</b><br><sub>Two threads side by side, each with its own composer</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/message-square-text.svg" width="22" height="22" alt=""><br><b>Side chat</b><br><sub>A second conversation without leaving the thread</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/chart-column.svg" width="22" height="22" alt=""><br><b>Charts and live pages</b><br><sub>Answers draw charts, diagrams and sandboxed HTML</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/video.svg" width="22" height="22" alt=""><br><b>Agents watch video</b><br><sub>Frames and a transcript from a file or link</sub></td>
  </tr>
  <tr><th colspan="4" align="left">Review and git</th></tr>
  <tr>
    <td valign="top"><img src="docs/assets/icons/features/file-diff.svg" width="22" height="22" alt=""><br><b>Changes per turn</b><br><sub>See, review or undo each turn's edits</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/git-branch.svg" width="22" height="22" alt=""><br><b>Worktrees</b><br><sub>Give a thread its own branch</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/git-pull-request.svg" width="22" height="22" alt=""><br><b>Pull request cards</b><br><sub>Checks, conflicts and merge, live</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/code-xml.svg" width="22" height="22" alt=""><br><b>Built-in editor</b><br><sub>Keep or undo the agent's hunks</sub></td>
  </tr>
  <tr><th colspan="4" align="left">Tools beside the thread</th></tr>
  <tr>
    <td valign="top"><img src="docs/assets/icons/features/square-terminal.svg" width="22" height="22" alt=""><br><b>Terminal</b><br><sub>A real one, next to every thread</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/globe.svg" width="22" height="22" alt=""><br><b>Browser</b><br><sub>Element picking, devtools, agent-driven</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/tablet-smartphone.svg" width="22" height="22" alt=""><br><b>iOS Simulator and Android</b><br><sub>Live, with touch. The Simulator needs a Mac; Android takes an emulator or a phone</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/mouse-pointer-click.svg" width="22" height="22" alt=""><br><b>Computer use</b><br><sub>Opt-in, in the background on a Mac</sub></td>
  </tr>
  <tr><th colspan="4" align="left">Accounts and secrets</th></tr>
  <tr>
    <td valign="top"><img src="docs/assets/icons/features/puzzle.svg" width="22" height="22" alt=""><br><b>Connections</b><br><sub>Gmail, Notion, GitHub and over 180 more, or your own MCP servers</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/key-round.svg" width="22" height="22" alt=""><br><b>Password managers</b><br><sub>1Password and Bitwarden, used for the agent with your OK</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/lock.svg" width="22" height="22" alt=""><br><b>Link</b><br><sub>Agents ask to pay; you approve each one (macOS, US and Canada)</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/shield-check.svg" width="22" height="22" alt=""><br><b>A bot’s own access</b><br><sub>Only the tools and accounts you give it</sub></td>
  </tr>
  <tr><th colspan="4" align="left">Phone and machines</th></tr>
  <tr>
    <td valign="top"><img src="docs/assets/icons/features/smartphone.svg" width="22" height="22" alt=""><br><b>Trek for iPhone</b><br><sub>Answer approvals away from your desk</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/bell-ring.svg" width="22" height="22" alt=""><br><b>Phone notifications</b><br><sub>Through your own iCloud, when an agent needs you</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/monitor-smartphone.svg" width="22" height="22" alt=""><br><b>Your other machines</b><br><sub>Start and follow threads on them</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/lock.svg" width="22" height="22" alt=""><br><b>Pinned TLS pairing</b><br><sub>Over your LAN or Tailscale</sub></td>
  </tr>
  <tr><th colspan="4" align="left">Native</th></tr>
  <tr>
    <td valign="top"><img src="docs/assets/icons/features/app-window-mac.svg" width="22" height="22" alt=""><br><b>Menu bar and tray</b><br><sub>Idle, working or needs you</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/refresh-cw.svg" width="22" height="22" alt=""><br><b>Signed updates</b><br><sub>Stable, Beta or Nightly; never mid-turn</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/palette.svg" width="22" height="22" alt=""><br><b>Themes and backgrounds</b><br><sub>Four themes, Paper or Night, glass; painted and ASCII art</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/feather.svg" width="22" height="22" alt=""><br><b>Light and fast</b><br><sub>Rust and GPUI, drawn on the GPU</sub></td>
  </tr>
  <tr><th colspan="4" align="left">Bots, learning and your own changes</th></tr>
  <tr>
    <td valign="top"><img src="docs/assets/icons/features/send.svg" width="22" height="22" alt=""><br><b>Bots</b><br><sub>Give a bot a task; reach it from Telegram</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/graduation-cap.svg" width="22" height="22" alt=""><br><b>Study</b><br><sub>Learn, practise or quiz with an agent as tutor</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/puzzle.svg" width="22" height="22" alt=""><br><b>Plugins</b><br><sub>Themes, mods and pages; ask an agent for one</sub></td>
    <td valign="top"><img src="docs/assets/icons/features/sigma.svg" width="22" height="22" alt=""><br><b>Math, typeset</b><br><sub>TeX in answers, while prices and shell stay as written</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/mac/basecamp-night.png">
        <img src="docs/assets/screenshots/mac/basecamp-paper.png" alt="Basecamp: what needs you today, with turns, tokens and failures">
      </picture>
      <p align="center"><sub><b>Basecamp</b>: today across every agent</sub></p>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/mac/editor-night.png">
        <img src="docs/assets/screenshots/mac/editor-paper.png" alt="The editor, with an agent chat beside the code">
      </picture>
      <p align="center"><sub><b>Editor</b>: the agent beside your code</sub></p>
    </td>
  </tr>
</table>

## Works with

Trek drives each vendor's own CLI, so your subscriptions work as they do in the terminal. Trek never copies or sends those credentials.

<table>
  <tr><th colspan="7" align="left">Agents</th></tr>
  <tr>
    <td align="center" width="14%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/claude-code.png"><img src="crates/trek-assets/assets/logos/light/claude-code.png" width="36" height="36" alt=""></picture><br><sub>Claude Code</sub></td>
    <td align="center" width="14%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/codex.png"><img src="crates/trek-assets/assets/logos/light/codex.png" width="36" height="36" alt=""></picture><br><sub>Codex</sub></td>
    <td align="center" width="14%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/opencode.svg"><img src="crates/trek-assets/assets/logos/light/opencode.svg" width="36" height="36" alt=""></picture><br><sub>OpenCode</sub></td>
    <td align="center" width="14%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/cursor.svg"><img src="crates/trek-assets/assets/logos/light/cursor.svg" width="36" height="36" alt=""></picture><br><sub>Cursor</sub></td>
    <td align="center" width="14%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/github-copilot.svg"><img src="crates/trek-assets/assets/logos/light/github-copilot.svg" width="36" height="36" alt=""></picture><br><sub>GitHub Copilot</sub></td>
    <td align="center" width="14%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/droid.png"><img src="crates/trek-assets/assets/logos/light/droid.png" width="36" height="36" alt=""></picture><br><sub>Droid</sub></td>
    <td align="center" width="14%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/kimi.svg"><img src="crates/trek-assets/assets/logos/light/kimi.svg" width="36" height="36" alt=""></picture><br><sub>Kimi</sub></td>
  </tr>
  <tr>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/qwen-code.png"><img src="crates/trek-assets/assets/logos/light/qwen-code.png" width="36" height="36" alt=""></picture><br><sub>Qwen Code</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/grok.svg"><img src="crates/trek-assets/assets/logos/light/grok.svg" width="36" height="36" alt=""></picture><br><sub>Grok</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/devin.png"><img src="crates/trek-assets/assets/logos/light/devin.png" width="36" height="36" alt=""></picture><br><sub>Devin</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/goose.svg"><img src="crates/trek-assets/assets/logos/light/goose.svg" width="36" height="36" alt=""></picture><br><sub>Goose</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/amp.png"><img src="crates/trek-assets/assets/logos/light/amp.png" width="36" height="36" alt=""></picture><br><sub>Amp</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/pi.png"><img src="crates/trek-assets/assets/logos/light/pi.png" width="36" height="36" alt=""></picture><br><sub>Pi</sub></td>
    <td align="center"><sub>+ any agent that speaks <a href="https://agentclientprotocol.com">ACP</a></sub></td>
  </tr>
  <tr><th colspan="7" align="left">API keys and local models</th></tr>
  <tr>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/anthropic.svg"><img src="crates/trek-assets/assets/logos/light/anthropic.svg" width="36" height="36" alt=""></picture><br><sub>Anthropic</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/openai.png"><img src="crates/trek-assets/assets/logos/light/openai.png" width="36" height="36" alt=""></picture><br><sub>OpenAI</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/gemini.svg"><img src="crates/trek-assets/assets/logos/light/gemini.svg" width="36" height="36" alt=""></picture><br><sub>Gemini</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/openrouter.png"><img src="crates/trek-assets/assets/logos/light/openrouter.png" width="36" height="36" alt=""></picture><br><sub>OpenRouter</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/deepseek.svg"><img src="crates/trek-assets/assets/logos/light/deepseek.svg" width="36" height="36" alt=""></picture><br><sub>DeepSeek</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/xai.svg"><img src="crates/trek-assets/assets/logos/light/xai.svg" width="36" height="36" alt=""></picture><br><sub>xAI</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/mistral.svg"><img src="crates/trek-assets/assets/logos/light/mistral.svg" width="36" height="36" alt=""></picture><br><sub>Mistral</sub></td>
  </tr>
  <tr>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/groq.png"><img src="crates/trek-assets/assets/logos/light/groq.png" width="36" height="36" alt=""></picture><br><sub>Groq</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/ollama.svg"><img src="crates/trek-assets/assets/logos/light/ollama.svg" width="36" height="36" alt=""></picture><br><sub>Ollama</sub></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/trek-assets/assets/logos/dark/lmstudio.svg"><img src="crates/trek-assets/assets/logos/light/lmstudio.svg" width="36" height="36" alt=""></picture><br><sub>LM Studio</sub></td>
    <td align="center"><sub>llama.cpp<br>MLX</sub></td>
    <td align="center" colspan="3"><sub>Any OpenAI-compatible endpoint</sub></td>
  </tr>
</table>

<sub>API and local models get Trek's own tools (read, edit, write, run) behind the same approval gates. A gateway, LiteLLM, vLLM or a model server on another computer is one more provider: add its address in Settings › Models ([docs/CUSTOM_ENDPOINTS.md](docs/CUSTOM_ENDPOINTS.md)).</sub>

## How it compares

Trek is one of several apps that run coding agents in parallel. The pages linked below take their facts from each maker's own pages, and each comparison says what the other app does better.

| | Runs on | Licence | A git worktree per task |
| --- | --- | --- | --- |
| **Trek** | macOS, Windows 11, Linux (preview) | Apache-2.0 | When you choose |
| [Conductor](https://trekdesktop.com/compare/conductor/) | macOS | Proprietary | Yes |
| [Orca](https://trekdesktop.com/compare/orca/) | macOS, Windows, Linux | MIT | Yes |
| [T3 Code](https://trekdesktop.com/compare/t3-code/) | macOS, Windows, Linux | MIT | When you choose |
| [Paradev](https://trekdesktop.com/compare/superset/) (formerly Superset) | macOS, Linux (experimental) | MIT | Yes |

More: [open-source Conductor alternatives](https://trekdesktop.com/guides/conductor-alternatives/), [Claude Code and Codex on Windows and Linux](https://trekdesktop.com/guides/run-claude-code-and-codex-on-windows-and-linux/), and [every comparison](https://trekdesktop.com/compare/).

## Built with

<table>
  <tr>
    <td align="center" width="96"><img src="docs/assets/icons/tech/rust.svg" width="44" height="44" alt=""><br><sub>Rust</sub></td>
    <td align="center" width="96"><img src="docs/assets/icons/tech/gpui.svg" width="44" height="44" alt=""><br><sub>GPUI</sub></td>
    <td align="center" width="96"><img src="docs/assets/icons/tech/tokio.svg" width="44" height="44" alt=""><br><sub>Tokio</sub></td>
    <td align="center" width="96"><img src="docs/assets/icons/tech/sqlite.svg" width="44" height="44" alt=""><br><sub>SQLite</sub></td>
    <td align="center" width="96"><img src="docs/assets/icons/tech/swift.svg" width="44" height="44" alt=""><br><sub>SwiftUI</sub></td>
  </tr>
</table>

## Install

**From the command line**: each of these installs the latest release, checks its SHA-256 first, and does nothing if that version is installed already. [docs/INSTALL.md](docs/INSTALL.md) has the options for each.

| | |
| --- | --- |
| macOS, Linux | `curl -fsSL https://trekdesktop.com/install.sh \| sh` |
| macOS (Homebrew) | `brew install --cask dokyit/trek/trek` |
| Windows (PowerShell) | `irm https://trekdesktop.com/install.ps1 \| iex` |
| Windows (winget) | `winget install dokyit.Trek` (once [winget's review](https://github.com/microsoft/winget-pkgs/pull/493611) lists it) |
| Chromebook (Linux turned on) | `curl -fsSL https://trekdesktop.com/install.sh \| sh -s -- --deb` |
| Any, with Node | `npx trek-desktop` |

Or download it yourself:

**macOS** (13 or later, Apple silicon or Intel)

1. Download the `.dmg` for your Mac from [the latest release](https://github.com/dokyit/Trek/releases/latest) (`darwin-aarch64` for Apple silicon, `darwin-x86_64` for Intel) and drag **Trek** to **Applications**.
2. Open it. Releases are signed with Trek's Developer ID and notarized by Apple, so macOS opens Trek the first time without asking.
3. Install and log in to the agents you use (`claude`, `codex`, `opencode`, …). Trek finds them on your `PATH`.

**Windows** (11, x64)

1. Run [`Trek-Setup-x86_64.exe`](https://github.com/dokyit/Trek/releases/latest/download/Trek-Setup-x86_64.exe), or unpack the portable `.zip` from the [release page](https://github.com/dokyit/Trek/releases/latest) into a folder of its own.
2. Not Authenticode-signed yet: SmartScreen asks once. Click **More info › Run anyway**.

<details>
<summary>How Windows differs from the Mac</summary>
<br>

- A tray icon and taskbar badge instead of the menu bar icon and Dock badge.
- No menu bar: every command is in the palette (Ctrl+K), Settings or a context menu. Shortcuts use Ctrl where the Mac uses ⌘.
- Dictation runs on the PC with an on-device speech model (141 MB): the first click of the mic asks before downloading it, and what you say never leaves the PC. Where it can't run, the mic points to Win+H. Snapshots go through Snipping Tool.
- Closing the window keeps Trek in the tray, agents still working: its tray icon (behind the ^ arrow if Windows tucked it away) brings the window back, and its menu quits. Settings › General turns that off; then closing quits, asking first while agents are working.
- The iPhone tool works through Apple Devices (from the Microsoft Store): the phone's apps, files and AssistiveTouch, for you and agents. On a PC, taps and screen stills come through CoreDevice once the phone's developer disk image, copied from a Mac's Xcode, is mounted. The live screen stream needs Trek on a Mac.
- No iOS Simulator tool.
- The Browser's ad blocker is off until you turn it on in its ⋯ menu (it downloads about 46 MB of lists).
- The first time the phone server is on, allow Trek through Windows Firewall on private networks.
- Windows 10 22H2 works on a best-effort basis.
- Keep Trek out of folders that Controlled folder access guards (Documents, Desktop…), or updates can't install. Settings › Updates can move it.
- Logs: `%LOCALAPPDATA%\Trek\logs`.
- Every feature, platform by platform: [docs/PARITY.md](docs/PARITY.md).

</details>

**Linux**, a preview (Ubuntu 22.04, Debian 12, Fedora 36 or later; x86_64 or Arm):

1. Ubuntu or Debian: download `trek_<version>_amd64.deb` (`_arm64.deb` on Arm) and run `sudo apt install ./trek_<version>_amd64.deb`, which brings what Trek needs. Trek says in **Settings › Updates** when a new version is out; download its `.deb` to update.
2. Chromebook: turn on Linux in **Settings › About ChromeOS › Developers**, then install the `.deb` as on Debian, in its terminal (or the `--deb` command above).
3. Anywhere else: download `Trek-<version>-linux-x86_64.AppImage` (`linux-aarch64` on Arm), `chmod +x` it and run it. It needs GTK 3 and WebKitGTK 4.1 from your package manager (it names them if they're missing), adds itself to your app menu, and updates itself from **Settings › Updates**.

<details>
<summary>How Linux differs</summary>
<br>

- Trek runs as an X11 window, in a Wayland session through Xwayland, so the desktop frames it and the Browser can work; `TREK_WAYLAND=1` opts into native Wayland, without them.
- A tray icon where the desktop shows them (Ubuntu does; GNOME elsewhere needs the AppIndicator extension). No menu bar: the palette (Ctrl+K), Settings and context menus have every command.
- Keys are kept in your desktop's keyring (GNOME Keyring or KWallet).
- Dictation runs on the computer with an on-device speech model (141 MB): the first click of the mic asks before downloading it, and what you say never leaves the computer. It records through PipeWire or PulseAudio.
- Not on Linux: the iOS Simulator and iPhone tools, and extensions and passkeys in the Browser, which its web engine (WebKitGTK) can't do. The Browser's ad blocker is off until you turn it on in its ⋯ menu (it downloads about 46 MB of lists). Computer use works in X11 sessions, in front. Snapshots use the desktop's screenshot portal or X11.
- Every feature, platform by platform: [docs/PARITY.md](docs/PARITY.md).

</details>

<a id="iphone"></a>**iPhone and iPad** (iOS or iPadOS 26)

1. Get [Trek: Coding Agent Inbox](https://apps.apple.com/app/trek-coding-agent-inbox/id6844135022) from the App Store. It's a free download, though not offered in every country.
2. On your computer, open **Settings › Phone & Machines**, turn on **Let your phone connect** and scan the code with the phone.

The app is free with one computer: its threads, approvals, questions and plans, notifications and dictation. Trek Plus is optional and adds more computers, starting threads from the phone (on a computer or on the device itself), every working thread in the Live Activity, asking Trek by voice, and themes, icons and background art. In the US it costs $4.99 a month or $29.99 a year, each with a 1-week free trial, or $79.99 once. The desktop app has no paid plan. To build the phone app yourself, see [ios/README.md](ios/README.md).

**Updates**: Trek updates itself from **Settings › Updates** (Stable, Beta or Nightly). Each update is checked against a minisign signature and installed when you restart Trek, never while an agent is working.

## Build from source

macOS needs full Xcode (GPUI compiles Metal shaders); Windows needs Visual Studio 2022 Build Tools (C++), the Windows SDK, CMake and LLVM (dictation's whisper.cpp is built from source, and its bindings need libclang). Rust comes from [`rust-toolchain.toml`](rust-toolchain.toml).

```sh
git clone https://github.com/dokyit/Trek && cd Trek
cargo run -p trek-app        # debug build
cargo test --workspace       # every test (CI runs them with cargo-nextest)
git config core.hooksPath script/hooks   # pre-push: rustfmt and the site's stamps (TREK_PRE_PUSH_FULL=1 adds what compiles)
```

On Xcode 26+, a missing Metal compiler is one command away: `xcodebuild -downloadComponent MetalToolchain`. App bundles, the mock agent and environment variables: [CONTRIBUTING.md](CONTRIBUTING.md).

## Docs

| Doc | What's in it |
| --- | --- |
| [Design decisions](docs/DECISIONS.md) | Why Trek is built the way it is |
| [iPhone design and protocol](docs/MOBILE.md) | Pairing, TLS pinning, the wire protocol |
| [Other machines](docs/MULTI-MACHINE.md) | Running a thread on another computer |
| [Performance](docs/PERFORMANCE.md) | Launch, memory and CPU on a Mac, measured, with the command to run it again |
| [Releasing](docs/RELEASING.md) | Channels, signing and the update path |
| [All docs](docs/README.md) | The full index |

## Status

Trek is **0.x**: used every day, moving fast. Expect rough edges.
Mac (Apple silicon and Intel), Windows x64, and Linux (x86_64 and Arm, a preview). History import covers Claude Code, Codex and OpenCode.
Trek asks once before sharing anonymous usage data, and sends nothing without a yes. What is sent is in [docs/PRIVACY.md](docs/PRIVACY.md).
See [open issues](https://github.com/dokyit/Trek/issues).

## Contributing

Bug reports, ideas and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).
Found a security issue? Please report it privately: [SECURITY.md](SECURITY.md).

The desktop app is free, and sponsoring doesn't unlock anything. If it saves you time and you'd like to help pay for build machines and testing, you can [sponsor it on GitHub](https://github.com/sponsors/dokyit).

## License

[Apache-2.0](LICENSE). Third-party notices are in [NOTICE](NOTICE).

The license covers the code, not the Trek name or logo. A fork must use its own name and logo, though it may say it's based on Trek. See [TRADEMARKS.md](TRADEMARKS.md).

<sub>Trek isn't affiliated with or endorsed by Anthropic, OpenAI, Google, Microsoft or any other maker of the agents it runs. Their names and logos belong to their owners and are shown only to say which agent a thread uses. To have a mark changed or removed, open an issue.</sub>
