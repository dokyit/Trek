# Trek docs

Start with the [README](../README.md) for what Trek is and how to install it.

## Using and building Trek

| Doc | What's in it |
| --- | --- |
| [CONTRIBUTING](../CONTRIBUTING.md) | Setting up, the mock agent, the verify driver, tests, commit style |
| [iPhone app](../ios/README.md) | Building Trek for iPhone, demo mode, pairing with a Mac |
| [Privacy](PRIVACY.md) | What Trek sends, when, and what it never sends: every usage event and its properties |
| [Capture manifests](../media/README.md) | Making the screenshots and clips in these docs, deterministically |

## Design notes

| Doc | What's in it |
| --- | --- |
| [Decisions](DECISIONS.md) | Why Trek is built the way it is: stack, agents, permissions, import, updater, search, limits, sub-agents |
| [Controls](CONTROLS.md) | How buttons, fields, tabs, rows and cards look, their sizes and room, and the tests that hold it |
| [Colour](COLOUR.md) | What each colour means, on the desktop and the phone |
| [Cross-platform](CROSS_PLATFORM.md) | How the Mac and Windows builds stay one app: the architecture, the parity ledger and its checks, and what to do when changing Trek |
| [Mobile](MOBILE.md) | The iPhone companion and the phone-browser remote: architecture, pairing, TLS pinning, security model, wire protocol |
| [iPhone Mirroring](IPHONE-MIRRORING.md) | How macOS's iPhone Mirroring works end to end, what it needs, how Trek drives it, and how to read why it fails |
| [Bot replies](bot-replies.md) | How a Grok Bot routine's answer gets back to Trek, through a relay of the user's own |
| [Muse and Trek](muse.md) | How Meta's Muse uses Trek: setting it up, what it can do, the threat model, the keys and the protocol |
| [Other machines](MULTI-MACHINE.md) | Starting and following a thread on another computer |
| [Secrets](SECRETS.md) | How an agent uses a password, key or token by reference: the card, grants, the audit log and scrubbing |

## Records

Measurements and run logs, each as of the day it was made. They record what was true then and aren't a guide to the code.

| Doc | What's in it |
| --- | --- |
| [Parity](PARITY.md) | Every feature's status on each platform, generated from [`parity/ledger.toml`](parity/ledger.toml) |
| [The Windows sweep](parity/windows-sweep.md) | What the November 2026 sweep of the Windows build found, what was done about each finding, and what holds it |
| [Performance](PERFORMANCE.md) | Launch, memory and CPU on a Mac, measured, with the command to run it again |
| [Performance on Windows](PERF.md) | Frame times and long streams on Windows: the numbers, and what changed |
| [Prompt budget](PROMPT_BUDGET.md) | What Trek adds to every request of a vendor agent, measured, and the tests that bound it |

## Maintainers

| Doc | What's in it |
| --- | --- |
| [Installing from the command line](INSTALL.md) | install.sh, install.ps1, Homebrew, winget and npm, and how each follows releases |
| [Releasing](RELEASING.md) | Channels, signing keys, the Release workflow, how an update installs |
| [Security policy](../SECURITY.md) | Reporting vulnerabilities, supported versions |

## Images

README images live in [`assets/`](assets):

- `screenshots/mac/`: from `SIZE=1280x800 script/capture.sh mac/readme` (an isolated build with
  only the mock agent), resized to 2048 or 1200 px wide with 20 px (at 2048) transparent corners,
  then `oxipng -o 4 --strip safe` (lossless: a 256-colour palette merges Paper's near-white fills).
  `inbox-loop.gif` is `script/capture.sh mac/inbox-loop`, its first 12 s as a 960 px, 8 fps GIF.
- `screenshots/iphone/`: the demo mode, shot with `ios/scripts/shoot.sh` and framed.
- `screenshots/{mac,windows,linux}/platform-{night,paper}.png`, the Platforms table: the
  [README shots](../.github/workflows/readme-shots.yml) workflow (`gh workflow run readme-shots.yml`)
  runs `media/windows/readme.cmds` on each platform's own runner at 1280x860 and keeps the frames as
  artifacts; they're scaled to 1000 px wide with ffmpeg's lanczos, then `oxipng -o 4 --strip safe`.
- `icons/features/`: [Lucide](https://lucide.dev) icons (ISC, see the `LICENSE` there) in Trek's ember (`#EE5A24`).
- `icons/tech/`, `icons/platforms/`: tiles drawn around [Simple Icons](https://simpleicons.org) glyphs (CC0).
- `buttons/`, `trek-icon.png`: rendered from `assets/brand/` with Trek's own Inter.

Agent and provider logos in the README are the app's own, from
[`crates/trek-assets/assets/logos`](../crates/trek-assets/assets/logos).

The repository's social preview is [`.github/assets/social-preview.png`](../.github/assets/social-preview.png)
(1280×640, the navy hero beside the mark and the tagline). GitHub takes it only through the web:
Settings › General › Social preview.
