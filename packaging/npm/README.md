# trek-desktop

Installs [Trek](https://trekdesktop.com), the desktop app for running and watching coding agents
side by side, on macOS, Windows or Linux.

```sh
npx trek-desktop
```

It downloads the latest release from [GitHub](https://github.com/dokyit/Trek/releases/latest),
checks its SHA-256 and installs it: `Trek.app` into `/Applications` on a Mac, the AppImage into
`~/.local/bin` on Linux (or the `.deb` with `--deb`), the installer for the current user on Windows.
Running it again updates Trek to the latest release, or does nothing when it's current. Trek also
updates itself from Settings › Updates.

This package holds no app: it runs the same installer as `curl -fsSL https://trekdesktop.com/install.sh | sh`
and `irm https://trekdesktop.com/install.ps1 | iex`, shipped inside it.

| Option | What it does |
| --- | --- |
| `--version <x.y.z>` | A release other than the latest |
| `--dir <folder>` | Where to install |
| `--deb` | Linux: the `.deb` through apt (asks for sudo) |
| `--dry-run` | Say what it would do, change nothing |
| `--force` | Reinstall even when that version is installed |

More: [docs/INSTALL.md](https://github.com/dokyit/Trek/blob/main/docs/INSTALL.md). Apache-2.0.
