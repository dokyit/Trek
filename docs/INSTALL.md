# Installing Trek from the command line

Every method here installs the latest stable release from
[GitHub Releases](https://github.com/dokyit/Trek/releases/latest), checks the download's SHA-256 before
installing it, and does nothing when that version is installed already. Once installed, Trek updates
itself from **Settings › Updates** whichever way it came (apt updates the `.deb`).

| Platform | Command |
| --- | --- |
| macOS, Linux | `curl -fsSL https://trekdesktop.com/install.sh \| sh` |
| macOS | `brew install --cask dokyit/trek/trek` |
| Windows | `irm https://trekdesktop.com/install.ps1 \| iex` |
| Windows | `winget install dokyit.Trek` (once microsoft/winget-pkgs lists it, below) |
| Chromebook (Linux turned on) | `curl -fsSL https://trekdesktop.com/install.sh \| sh -s -- --deb` |
| macOS, Linux, Windows | `npx trek-desktop` |

Each release also carries `SHA256SUMS`, the SHA-256 of every file on it, for checking a download by
hand: `shasum -a 256 -c --ignore-missing SHA256SUMS` on a Mac, `sha256sum -c --ignore-missing
SHA256SUMS` on Linux. The release workflow writes it (`release.yml`, job "Checksums and Homebrew").

## install.sh (macOS and Linux)

```sh
curl -fsSL https://trekdesktop.com/install.sh | sh
```

The script is [`site/install.sh`](../site/install.sh): POSIX `sh`, needing only `curl` or `wget`, `tar`
and `shasum` or `sha256sum`. It reads the latest release's tag, downloads the build for this machine,
checks its SHA-256 against the release's `SHA256SUMS` (for a release from before those, against the
digest GitHub keeps of each download) and installs it:

- **macOS**: `Trek-<version>-darwin-<arch>.app.tar.gz` (Apple silicon or Intel, Rosetta shells
  included), unpacked to `/Applications/Trek.app`, or `~/Applications/Trek.app` when `/Applications`
  isn't writable. A download through `curl` isn't quarantined, so macOS opens this copy without the
  Open Anyway detour. It refuses while Trek is running from that place (a bundle replaced under a
  running Trek loses its Accessibility and Screen Recording permissions until it restarts).
- **Linux**: the AppImage as `~/.local/bin/trek`, which updates itself, with an app menu entry
  (`~/.local/share/applications/dev.trek.Trek.desktop`) and its icon. Trek needs GTK 3, WebKitGTK 4.1
  and git (`sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0 git` on Ubuntu).
- **Linux with `--deb`**: the `.deb` through `apt-get` (with `sudo` unless run as root), which brings
  what Trek needs; apt updates it with the rest of the system. On a Chromebook, turn on Linux first
  (**Settings › About ChromeOS › Developers**): its container is Debian, so `--deb` is the one to use,
  run in its terminal.

It never uses `sudo` unless `--deb` asks for it. Options go after `sh -s --`:

```sh
curl -fsSL https://trekdesktop.com/install.sh | sh -s -- --dry-run
```

| Option | Environment | What it does |
| --- | --- | --- |
| `--version <x.y.z>` | `TREK_VERSION` | A release other than the latest |
| `--dir <folder>` | `TREK_INSTALL_DIR` | Where to install: the folder `Trek.app` goes into on macOS, the AppImage's on Linux |
| `--deb` | | Linux: the `.deb` through apt instead of the AppImage |
| `--dry-run` | `TREK_DRY_RUN=1` | Say what it would do, change nothing |
| `--force` | | Reinstall even when that version is installed |

To uninstall: drag Trek to the Bin (macOS); `rm ~/.local/bin/trek ~/.local/bin/trek.version
~/.local/share/applications/dev.trek.Trek.desktop` (the AppImage); `sudo apt remove trek` (the `.deb`).

## Homebrew (macOS)

```sh
brew install --cask dokyit/trek/trek
```

The cask lives in [dokyit/homebrew-trek](https://github.com/dokyit/homebrew-trek) (`Casks/trek.rb`):
the release's `.dmg` for Apple silicon or Intel, macOS 13 or later. Naming it in full taps the
repository and trusts that cask (Homebrew asks third-party taps to be trusted); `brew tap dokyit/trek
&& brew trust dokyit/trek` trusts the whole tap, after which `brew install --cask trek` works.

Trek isn't notarized yet, so a copy Homebrew downloads is quarantined and macOS blocks its first
launch: open it once, then **System Settings › Privacy & Security › Open Anyway**, or run
`xattr -dr com.apple.quarantine /Applications/Trek.app` before opening it. (Homebrew no longer has
`--no-quarantine`.) The cask's caveats say so.

The cask says `auto_updates true`, since Trek updates itself: `brew upgrade` leaves it alone unless
`--greedy`. `brew uninstall --cask --zap trek` also removes Trek's settings, history, caches and logs.

**How the cask follows releases**: after a stable release publishes, the release workflow's
"Checksums and Homebrew" job writes `SHA256SUMS` and runs
[`script/lib/bump-cask.sh`](../script/lib/bump-cask.sh), which sets the cask's `version` and its two
`sha256`s from it, and pushes that to the tap. It pushes with a deploy key: the secret
`HOMEBREW_TAP_DEPLOY_KEY` on dokyit/Trek holds the private half, and dokyit/homebrew-trek has the
public half as a deploy key with write access (Settings › Deploy keys, "Trek release workflow"). It
can write to that one repository only. Without the secret the step warns and the cask stays where it
was. To replace the key:

```sh
ssh-keygen -t ed25519 -N '' -C 'dokyit/Trek release.yml -> homebrew-trek' -f /tmp/tap
gh repo deploy-key add /tmp/tap.pub --repo dokyit/homebrew-trek --allow-write --title 'Trek release workflow (HOMEBREW_TAP_DEPLOY_KEY)'
gh secret set HOMEBREW_TAP_DEPLOY_KEY --repo dokyit/Trek < /tmp/tap
rm /tmp/tap /tmp/tap.pub
```

(and delete the old key under the tap's Settings › Deploy keys). To bump the cask by hand:
`script/lib/bump-cask.sh Casks/trek.rb <version> SHA256SUMS` in a clone of the tap, with that release's
`SHA256SUMS`.

There's no Linux formula or cask: on Linux it would only wrap the AppImage, which `install.sh`
already installs and which updates itself, so Homebrew would fall out of step with it.

## install.ps1 (Windows)

```powershell
irm https://trekdesktop.com/install.ps1 | iex
```

The script is [`site/install.ps1`](../site/install.ps1), for Windows PowerShell 5.1 and PowerShell 7.
It downloads the release's `Trek-Setup-x86_64.exe`, checks its SHA-256 the same way, and runs it
silently for the current user (`/VERYSILENT /CURRENTUSER`): Trek goes to
`%LOCALAPPDATA%\Programs\Trek` with a Start menu entry, and no administrator is needed. It reads the
installed version from `trek.exe`, so a second run does nothing. Arm PCs run the x64 build through
Windows' emulation. Options, as environment variables before `irm`, or as parameters when run as a
file or a script block:

```powershell
$env:TREK_DRY_RUN = 1; irm https://trekdesktop.com/install.ps1 | iex
& ([scriptblock]::Create((irm https://trekdesktop.com/install.ps1))) -Version 0.4.74 -Force
```

| Parameter | Environment | What it does |
| --- | --- | --- |
| `-Version <x.y.z>` | `TREK_VERSION` | A release other than the latest |
| `-Dir <folder>` | `TREK_INSTALL_DIR` | Where to install (`%LOCALAPPDATA%\Programs\Trek`) |
| `-DryRun` | `TREK_DRY_RUN=1` | Say what it would do, change nothing |
| `-Force` | | Reinstall even when that version is installed |

To uninstall: Settings › Apps › Trek › Uninstall.

## winget (Windows)

```powershell
winget install dokyit.Trek
```

The manifests are in [`packaging/winget/`](../packaging/winget/) as they were submitted to
[microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) (pull request
[#493611](https://github.com/microsoft/winget-pkgs/pull/493611), from dokyit's fork): the Inno
installer, user scope, `ProductCode` `Trek_is1`. Until that's merged, `winget install` doesn't find
Trek. Their bot asks the contributor to agree to Microsoft's CLA once, by commenting
`@microsoft-github-policy-service agree` on the pull request; then their validation runs the installer
in a sandbox and a moderator merges it.

Later versions are pull requests to winget-pkgs too. [Komac](https://github.com/russellbanks/Komac)
writes and submits them (`brew install komac`):

```sh
GITHUB_TOKEN=$(gh auth token) komac update dokyit.Trek --version <version> \
  --urls https://github.com/dokyit/Trek/releases/download/v<version>/Trek-Setup-x86_64.exe --submit
```

Their automation (wingetbot) also proposes updates for packages it watches, but that isn't to be
relied on. Doing it from the release workflow would need a token with `public_repo` scope from the
dokyit account as a secret.

## npm

```sh
npx trek-desktop
npm install -g trek-desktop && trek-desktop
```

[`packaging/npm`](../packaging/npm) is the package `trek-desktop`: a few lines of Node that run the
installer the site serves, shipped inside it (`prepack` copies `site/install.sh` and
`site/install.ps1` in): `install.sh` on macOS and Linux, `install.ps1` through PowerShell on Windows.
Its options are install.sh's (`--version`, `--dir`, `--dry-run`, `--force`, `--deb`), mapped onto
install.ps1's on Windows. Installing it doesn't install Trek (it has no `postinstall`); running
`trek-desktop` does, and running it again updates Trek to the latest release. Its own version
changes only when the installers do.

**Publishing it** (needs the npm account that will own it, signed in):

```sh
cd packaging/npm
npm login                     # once
npm test                      # copies the installers in and runs a dry run
npm publish --access public   # prepack copies the installers into the package first
npx trek-desktop --dry-run    # from anywhere, to see it live
```

To publish a change to the installers later, raise `version` in `packaging/npm/package.json` and
publish again.

## What tests them

The workflow [`installers.yml`](../.github/workflows/installers.yml) runs on every change to these
files: `install.sh` on Linux x86_64 and Arm (the AppImage, then the `.deb` through apt) and on macOS,
`install.ps1` on Windows (under `irm | iex` and as a file), the npm package packed and run through
`npx` on macOS and Windows, and `bump-cask.sh` on the tap's cask; each install runs twice, the second
time to see it do nothing. The tap's own CI runs `brew style` and `brew audit` on the cask.
