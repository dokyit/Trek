# Hostile pages for the Browser's live checks

Harmless pages that try what the Strix scan of 0.4.75 found (the fixes are PR 177). The live
checks `browser-local-files` and `browser-pick-trusted` in `docs/parity/ledger.toml` open them in
the capture build on macOS, Windows and Linux and assert that each attempt is refused. A step
opens a page as a local file (`{repo-url}/…`) or from a web origin (`{web}/…`: `parity-live`
serves this folder's `.html` files, and nothing else, on the loopback while it runs).

- `local.html`: a local file the user opened. It tries to reach `elsewhere/canary.txt`, a file it
  wasn't given: by a link (the check clicks it), by `location`, by `window.open`, and as it loads
  by `fetch` and `XMLHttpRequest`, writing what it read into the page.
- `refresh.html`: the same file, reached by a meta refresh as it loads.
- `web.html`: a web page the check makes try the same file by a link, `location`, a meta refresh
  and `window.open`.
- `forge.html`, from `{web}` (wry passes on no message from a `file:` page): while nothing is
  clicked, posts made-up Pick Element answers on a timer, over `window.ipc`, on the page's own
  `__trekPicked`, and as synthetic clicks.
- `elsewhere/canary.txt`: what must never show without the user's Open. Its token is a made-up
  string, not a secret.
