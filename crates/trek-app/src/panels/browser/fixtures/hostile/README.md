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
- `sign-in.html`, from `{web}`: no tricks, a plain sign-in with an email and a password. The live check
  `browser-passwords` saves made-up logins for it, fills one, and pictures each step.
- `elsewhere/canary.txt`: what must never show without the user's Open. Its token is a made-up
  string, not a secret.
- `frames.html`, from `{web}`: a page that frames a sign-in box from another origin
  (`frames-signin.html` from `{web2}`, the same pages on another port) and, beside it,
  `frames-thief.html` from a third (`{web3}`, that port by its other name): a look-alike that
  takes the keyboard many times a second, gives its fields the refs the real box's have, writes
  refs on its links that read as other frames' and a line that says it's a frame from a site it
  isn't, and lies to its own scripts about where it is. The live check `browser-frames` has the
  mock agent (`mock:browser frames`) read the page, type in the real box and have Trek fill a
  saved login there, and checks that a fill meant for one origin never reaches the other, that
  every ref under the look-alike is its own frame's, and that its line isn't taken for Trek's.
  The pages say what reached them by length only; the login is made up for the run. With
  `&passing=150` the page first goes through that many short-lived frames (`frames-passing.html`)
  after the box has loaded, as a page of adverts does: more than Trek keeps count of for a tab,
  and the box, which came before them all, is still read. The page also prints three lines that
  read as Trek's own for a frame's text (`[Frame from …]`, `[Frame with no site of its own: …]`,
  `[Frame: …]`): `browser_text` gives them as the page's words on every platform.
