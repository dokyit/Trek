# Releasing Trek

Releases are GitHub releases of [dokyit/Trek](https://github.com/dokyit/Trek). Every Trek build from this
repository trusts the minisign public key in `assets/update/minisign.pub`, checks the feed of the channel
the user picked, and installs a release only if its archive matches that key.

## One-time setup (on the Mac that publishes)

1. **Tools**: `brew install minisign resvg`, `gh auth login` (with push access to the repo).
2. **Code-signing identity**: `script/signing-identity.sh`. It creates a self-signed certificate called
   "Trek Local Signing" (RSA 2048, ten years), keeps the key and certificate in
   `~/.trek-signing/codesign.p12` (mode 600; its password is in `codesign.p12.password` next to it) and
   imports it into the login keychain with only `/usr/bin/codesign` allowed to use the key. No trust
   settings are changed and no password prompt appears; codesign signs fine with an untrusted
   certificate. `script/signing-identity.sh --check` shows which identity bundles will be signed with:
   `$TREK_SIGN_IDENTITY`, else "Trek Local Signing", else "Shelf Dev" (an older self-signed identity on
   the maintainer's Mac), else ad-hoc. A real release refuses anything but Trek Local Signing unless
   `TREK_SIGN_IDENTITY` names another identity on purpose.

   Every release must be signed with the same certificate: macOS ties Accessibility and Screen Recording
   grants to it (the designated requirement is `identifier "dev.trek.Trek" and certificate leaf = H"…"`),
   so a new certificate means every user grants those permissions again. To publish from another Mac,
   import the same p12 there (`security import codesign.p12 -k login.keychain-db -P "$(cat
   codesign.p12.password)" -T /usr/bin/codesign`) instead of creating a new identity.
   With an Apple Developer ID, `TREK_SIGN_IDENTITY` names it and the release is notarized: see
   "Gatekeeper and notarization" below (the release workflow has done so since 0.4.79-beta.2).
   Without one, macOS asks once on first launch.
3. **Update signing key**: `~/.trek-signing/minisign.key` (mode 600), created with
   `minisign -G -p ~/.trek-signing/minisign.pub -s ~/.trek-signing/minisign.key`, which asks for a
   password. Only the public half is in the repository (`assets/update/minisign.pub`), compiled into
   every build by `trek-core/src/update.rs`.

   **Give the key a password.** Every installed Trek accepts an update signed with it, and this Mac
   runs coding agents as you: one with Full access (or a prompt injection that reaches a shell) can
   read any file you can, and file permissions and FileVault don't stop that. `release.sh` asks for
   the password at the signing step and warns when the key has none. To add one to an existing key
   without changing it: `minisign -C -s ~/.trek-signing/minisign.key` (the public key stays the
   same). Better still, sign on a machine that runs no agents, or keep the key on a hardware token.
   An older key made with `-W` has no password; `release.sh` still signs with it, after the warning.

   **Back up both files in `~/.trek-signing/`.** If the minisign secret key is lost, installed copies of
   Trek can't verify anything newer: publish a release signed with a new key, and users have to download
   that one by hand. If it leaks, rotate the same way. A fork that publishes its own releases builds with
   `TREK_UPDATE_PUBKEY=<base64 key line>` and points `feed_url` at its own releases.

## Channels

| Channel | GitHub release | Manifest URL Trek reads | Versions |
|---|---|---|---|
| Stable | `v<version>`, a normal release marked latest | `releases/latest/download/stable.json` | `0.3.0` |
| Beta | the prerelease under the fixed tag `beta` | `releases/download/beta/beta.json` | `0.3.0-beta.1` |
| Nightly | the prerelease under the fixed tag `nightly` | `releases/download/nightly/nightly.json` | `0.3.0-nightly.20261002` |

GitHub's `latest/download/` URL always resolves to the newest non-prerelease release, so stable needs no
moving parts. Beta and nightly can't use it (prereleases are never "latest"), so each lives in one
prerelease whose tag moves to the newest build and whose assets are replaced: the archive is uploaded first
and the manifest that points at it last, then older archives are deleted. Beta users also get stable
releases and nightly users get both: Trek checks every feed at or above its channel and takes the newest
release ("Which release is newer" below). Trek never installs an older or the same release, nor one its
channel doesn't carry (by the version's pre-release: none is stable, `beta.N` beta, anything else
nightly), whichever feed has it. So
while beta and nightly are behind the latest stable release, all three channels offer that release, and
Settings → Updates says so ("It's a stable release: there's no newer beta.").

**Which release is newer.** What a release contains decides, not its version alone. Semver can't order
two channels cut from the same `main`: `0.4.81-beta.2 < 0.4.81-nightly.20261211` (`nightly` sorts after
`beta`) whatever their code, so a nightly user was never offered a beta cut later the same day, and a beta
could be offered an earlier nightly. So each release records when the code it was built from was
committed (`script/lib/built.sh`: the newest commit that isn't a `Release v<version>` bump, in Unix
seconds). It's compiled into the app (`TREK_BUILT`) and signed into the release signature's trusted
comment as `built=<seconds>`, beside the version: the manifest isn't signed, so a manifest can't pass an
old archive off as new. `release.yml` works it out once, in its first job, for every platform.

`Build::newer_than` (crates/trek-core/src/update.rs) compares two releases:

- Both say when their code was committed, and the times differ: the later code is newer, whatever the
  versions. A beta cut at 22:00 is newer than that morning's nightly; the next morning's nightly is newer
  than the beta; a stable release promoted from an older beta isn't newer than a nightly of later code.
- Built from the same code (a beta's commit released as stable), or either doesn't say: semver.
  `0.3.0-beta.2 < 0.3.0`, so beta users move to the stable release of their beta's commit.
- A release that doesn't say is from before releases did, so it is never newer than one that does.
  Trek's that don't say (any before this, and builds that aren't releases) go by semver alone.
- Switching from nightly back to stable waits for the next stable release rather than downgrading.
  Switching channels discards an update the old channel already downloaded, so it is never installed.

Trek's from before this order by version only, so a nightly of theirs still never takes a beta of the
same version. The next nightly reaches them: it is dated the next day, so its version sorts after
theirs, and it is built from `main`, which has the beta's code.

`release.sh` enforces this: a new version must be newer than the last release of its own channel and of
the channels its users also get (beta: stable; nightly: stable and beta), and not older than the
workspace version.

Only stable releases move the branch. `[workspace.package] version` in `Cargo.toml` is always the last
stable version; a stable release commits `Release v<version>` on the branch and tags it. A beta or nightly
is built from `HEAD` with its version set for the build only, and the exact sources it was built from
(`HEAD` plus the version bump) are recorded as a commit off the branch that its tags point at: `v<version>`
and the moving `beta` tag for a beta, only the moving `nightly` tag for a nightly (its message names the
version). Afterwards the working tree is back at the workspace version, so prereleases never pile up
version commits on `main` and a nightly never blocks the next beta.

`feed_url` in settings.toml is `https://github.com/dokyit/Trek/releases` by default (settings files that
still name the old `trek-app/trek` placeholder are migrated on load). It can also be a template with
`{channel}` (`http://127.0.0.1:8765/{channel}.json`) or one manifest URL ending in `.json`.

## Nightly, beta, then stable

Work reaches users in three steps, each from a commit the one before it tested. A stable release is
never whatever `main` is that day: it is a beta that held up, built again from the beta's own commit.
(0.4.73 to 0.4.75 went out in two days, each straight from `main`.)

| Step | When | From | How |
|---|---|---|---|
| Nightly | once a day, by itself | `main`'s head, when it has app code the last nightly lacks and CI passed on it | `.github/workflows/nightly.yml` dispatches `release.yml` |
| Beta | when a batch of pull requests has merged | `main`'s head, CI passed | `./bin/agent-cli release notes`, then `release beta` prints the line |
| Stable | when the beta passed its gate | the beta's commit, not `main` as it is by then | `./bin/agent-cli release notes --version X.Y.Z`, then `release promote` prints the lines |

```sh
./bin/agent-cli release            # each channel's last version, runs going, the next line
./bin/agent-cli release notes      # draft the users' notes (dist/release-notes/<version>.md); read them over
./bin/agent-cli release beta       # the batch is merged: gh workflow run release.yml … -f channel=beta -F notes=@…
./bin/agent-cli release gate       # is the beta ready? one line per check
./bin/agent-cli release promote    # the gh lines that release it as stable; refused until the gate passes
```

`agent-cli` prints the `gh` lines and never dispatches a release itself. No step builds Trek on your
own machine: the gate takes CI and a Live run of the commit. (`./bin/agent-cli release verify`, in a
checkout of the beta's tag, is there to run verify-trek's whole check on this Mac as well; it is the
one command that acts, writing a commit status.) The rules are enforced where a release is made,
in `release.yml`, so a dispatch typed by hand meets them too. `beta`, `gate` and `promote` refuse to
answer from a checkout whose release tools are behind `main`'s: run them from an up-to-date one.

**Nightly.** `nightly.yml` runs at 08:23 UTC on a Linux runner for well under a minute and, most
days nothing merged, stops there (`script/release-flow.py nightly`). It dispatches
`<next stable version>-nightly.<date>` only when all of these hold:

- `main`'s head has code the last nightly wasn't built from. A release commit, or the merge that
  brings one back to `main`, changes only the version and counts as the commit under it; so do
  commits that touch no app code (`script/live-plan.py`: the docs, the site, the iPhone app, a
  crate's tests).
- CI passed on that commit (`script/ci-gate.py`, as for any release). Still running or failed: no
  nightly, and the next day's run takes it.
- No other release run is queued or going. A release holds two of the account's five macOS runners
  for most of an hour, and a stable one on `main` pushes its version there.
- Today's nightly isn't out already.

`gh workflow run nightly.yml` decides now; `-f dry_run=true` says what it would dispatch. A pull
request that changes the workflow or the scripts it runs gets a dry run of it as a check. A nightly
goes out without notes of its own: users see one line saying it's the newest changes before Beta
("Release notes" below), and Settings → Updates links the comparison on GitHub.

**Beta.** One per batch: `./bin/agent-cli release beta` names the next version (`0.4.76-beta.1`,
then `.2` for a fix to the same batch; when a beta of a later version is already out, as
`0.4.81-beta.1` with `0.4.78` stable, every channel follows that version), says whether CI has
passed on `main`'s head and whether the notes are ready ("Release notes" below), and prints the
dispatch. The beta's tag, `v0.4.76-beta.1`, is `main`'s head with only the version changed
("Channels" above); that head is the commit the stable release will be built from. A fix found in
beta merges to `main` like anything else and goes out as the next beta, which starts the gate again.

**Stable.** `./bin/agent-cli release notes --version 0.4.76` drafts the stable release's notes,
from everything since the last stable release (the betas' together). `./bin/agent-cli release
promote` runs the gate below and prints:

- while `main` is still the beta's commit: `gh workflow run release.yml --ref main -f version=0.4.76
  -f channel=stable`, the release as it always was. Don't push to `main` until it ends.
- when `main` has moved on (the usual case after a day's soak): two lines. The first makes a branch
  `release/v0.4.76` at the beta's commit (`gh api repos/dokyit/Trek/git/refs …`), the second
  dispatches `release.yml` on it. `release.sh` commits `Release v0.4.76` there and tags it, so
  nothing merged since the beta is in the build, and pushes to `main` meanwhile don't disturb the
  run. Its last job, **Version back to main**, brings the version to `main`
  (`script/lib/release-finish.sh back`): a merge commit whose tree is `main`'s with only the version
  changed (Cargo.toml's line and the workspace's own packages in Cargo.lock, those `main` has added
  since too), so `main` has the tag in its history and its next release starts from the right
  version. Then it deletes the branch, once every platform is out. If it can't (someone set another
  version on `main`), it says so and what to do by hand; the release itself is out by then.

That merge commit, like a release commit, is pushed by the workflow's token, so CI doesn't run on
it. It doesn't need to: the gates take CI on the commit under it, having proved from the diff that
only the version differs (`release-finish.sh settled`).

### The beta gate

`release.yml`'s first job has a step **Tested in beta** for a stable release
(`script/release-flow.py stable-ok <commit> <version>`); `./bin/agent-cli release gate` runs the same
checks from a terminal. A stable release goes on only when the newest beta of its version was built
from the commit being released, and:

| Check | Passes when | If it doesn't |
|---|---|---|
| `beta` | the tag `v<version>-beta.N` is the newest beta of that version and is only the version bump of a commit | a later beta supersedes this one: promote that |
| `published` | the beta feed (`beta.json`) carries it for Apple silicon, Windows and Linux (x86_64 and Arm) | its release run hasn't finished, or failed: `gh run rerun <run id> --failed` finishes it |
| `ci` | CI passed on that commit, on macOS, Windows and Linux | |
| `live` | a Live run passed on macOS, Windows and Linux, of that commit (every push to `main` starts one) or of the beta's tag | `gh workflow run live.yml --ref v<beta>` (a later push to `main` cancels an earlier one's run) |
| `verify` | `ci` and `live` passed, or the tag's commit has the status `verify-trek`: success; never while that status is a failure | get `ci` and `live` to pass; for a recorded failure, fix it and cut the next beta, or if it was that machine's own, run `release verify` there again |
| `long run` | a run of `odd-texts.yml` on that commit or the beta's tag tried random texts for 10 minutes or more, and none stopped Trek. `release.yml` starts one on each beta's tag | one that failed stands, whatever ran since: fix it, cut the next beta. None yet: `gh workflow run odd-texts.yml --ref v<beta>` |
| `audit` | no dependency of that commit has a security notice, asked as the gate runs ("Security notices" below) | update it and cut the next beta, or name the notice |
| `soak` | the beta has been out for 24 hours (the feed's `pub_date`; the repository variable `TREK_BETA_SOAK_HOURS` changes it) | wait; the line says how long |
| `crashes` | neither PostHog (an `$exception` event whose `crashed_version` is the beta) nor Sentry (a fatal event of that release) has a crash of it, from users who allow crash reports | read the reports, fix, cut the next beta |

Its last line says what is missing, if anything.

**The proof doesn't need users.** A beta can be out for a day and nobody runs it, and then no crash
reports means nothing. The gate asks for no number of installs or hours of use, since a beta may have
none, but it says how many there were: "0 installs ran it, so this proves nothing about real use". What it asks for is
`crates/trek-app/tests/odd_texts.rs`: answers, tools, terminal output and pictures made at random,
which must not stop Trek or hold its window. CI runs those tests for seconds with texts that never
change; `odd-texts.yml` runs them for 12 minutes with new ones, on one Linux runner (about half an
hour with the build), once a day on `main` and on each beta. Its log has the test and the seed of a
failure and never the text; `TREK_ODD_SEED=<seed>` makes the text again, and so does the workflow's
`seed` setting, whose runs can't pass a beta. A new kind of text that
Trek learns to read or draw belongs in that test.

**Why CI and Live are enough for `verify`.** `trek-dev check --all` parses the shell scripts, runs
`agent-cli --selftest`, tests the workspace, builds the capture build and opens two pages of it. CI's
full suite (the only kind `ci` takes) does the first three, and Live's macOS job builds that capture
build of the same commit and runs every feature in the ledger in it. What differs is the machine: a
GitHub runner's macOS, not the maintainer's. The beta's soak is what runs it there.

The crash check needs a PostHog *personal* API key that can read the project (the project key in the
app can only add events): the secret `POSTHOG_PERSONAL_API_KEY` for the workflow, and
`~/.trek-bench/posthog-personal.key` for `agent-cli` (where `agent-cli downloads` reads it), with
the project id in the variable `TREK_POSTHOG_PROJECT` or `~/.trek-bench/posthog-project`. For Sentry,
which has crashes PostHog never gets (while quitting, or with no next launch), a token that reads
events (an internal integration's, with Issue & Event: Read): the secret `SENTRY_READ_TOKEN`, and
`~/.trek-bench/sentry-read.token`. `SENTRY_AUTH_TOKEN` can only add releases. Without a key its half
is skipped and the line says so. `./bin/agent-cli release crashes [--version 0.4.76-beta.1]` asks the
same of any version (the latest stable release by default), to watch a beta while it soaks; a dry run
of a stable release tries it too, so a key that stopped working is found before a promotion needs it.

A dry run reports what the gate found without enforcing it. **`-f skip_beta_check=true`** releases a
commit past the gate, for a fix that can't wait a day (`./bin/agent-cli release promote --untested`
prints that line, from `main`'s head, for the version of the beta `--version` names or else the next
one); the run's summary keeps what the gate said. It isn't the way
to ship a batch.

Tests of the gate: `python3 script/tests/release-flow.py` (the next versions, when a nightly goes, each check of
the gate; git and GitHub are stand-ins) and `bash script/tests/release-finish.sh` (the version
brought back to a `main` that moved, on throwaway repositories). CI's script tests run both.

### Security notices

A dependency can get a security notice at any time, also in the hour between CI's look at a commit
and its release. `script/audit.py` asks RustSec's list (`cargo audit`'s) about a `Cargo.lock` as of
now, in seconds, and names the crate, the notice and the version that fixes it. It runs:

- in CI, on each change to `Cargo.lock` and on full runs;
- every day in `nightly.yml`, on `main` and on the latest stable release: a notice fails that run;
- as `release.yml` starts, whatever the channel, and again in `release.sh` right before the first
  thing is published: a notice stops the release there, with nothing pushed;
- in the beta gate, so a promotion never rests on an older look.

Not being able to ask (no network) is no pass either. For a release that can't wait for the update,
**`-f accepted_advisories=RUSTSEC-2026-0001`** names the notice, or several by comma; only those are
let through, nothing accepts them all, and the run's summary says which. A dry run says what it found
and goes on. Tests: `python3 script/tests/audit.py`.

## Release notes

The notes are what people who use Trek read: under **What's new** in Settings → Updates (the
manifest's `notes`), in the iPhone's update line, and at the top of the GitHub release. So they say
what someone sees or gets, in plain words, grouped:

```markdown
## In short
- Reply to a bot and it carries on from there

## New
- Bots answer back: reply to a bot's message and it carries on from there.

## Improved
- Study and Bots on iPhone and iPad use the same icons as on the Mac.

## Fixed
- Long threads with Anthropic's API no longer stop with an error.
```

**In short** is what the update card shows by itself, before and after the update: up to five lines
of at most 80 characters, the ones most people would care about, each a plain phrase with no full
stop. It comes first and is written by hand for each beta and stable release (the drafter doesn't
guess it). It's part of the notes, so the manifest, the GitHub release and every Trek already out
there need nothing new: an older Trek shows it as the first section. Without it, the card shows the
first five lines of the notes, each up to the end of its first sentence, so a release that forgot it
still reads well. "See everything that changed" in the card leaves it out and shows the rest.

The card's picture needs nothing from a release either: it follows from the version's number
(`backgrounds::update_art`), one of Trek's eight paintings in turn, or the user's own background.

Never in them: prices, plans and what the business is weighing; CI, tests and the scrubber; the
feature map, the parity ledger and other docs; App Store Connect's setup and review; refactors, WIP
and save-point commits. Releases used to publish every commit subject since the last tag, and
0.4.81-beta.1 showed users all of those.

**Where they come from.** Every pull request has a `## Release notes` section
(`.github/PULL_REQUEST_TEMPLATE.md`): lines starting `New:`, `Improved:` or `Fixed:`, or `None` when
users see no change. Before a beta or stable release:

```sh
./bin/agent-cli release notes                    # the next beta: dist/release-notes/0.4.76-beta.2.md
./bin/agent-cli release notes --version 0.4.76   # a stable release: since the last stable
```

`script/release-notes.py` reads the pull requests merged since the channel's last release (as
`release.sh` picks it), takes their sections and writes the draft, grouped and without duplicates;
which pull request each line came from goes to the terminal, not the file. What it can't sort it
marks, in a way the check refuses until someone settles it: lines with no section under
`## Unsorted`, and pull requests with no section, and commits that came from no pull request, in a
comment. Read the draft as a user would, write lines for what's marked, cut what users won't notice,
and run `release notes` again: it checks the draft that's there (`--force` drafts it again).
`release beta` and `release promote` print the dispatch with `-F notes=@dist/release-notes/<version>.md`
and say whether the file passes.

**The check** (`trek_check_notes` in `script/lib/notes.sh`, tests in `script/tests/release-notes.sh`;
the drafter's in `script/tests/release-notes-draft.py`): `## In short` first if it's there (five
lines at most, 80 characters each), then `## New`, `## Improved` and `## Fixed` sections, each at
most once and none empty, of `- ` lines (a line indented two spaces goes on with the one above); no
comment left from the draft; no amount of money; none of the internal words in `TREK_NOTES_INTERNAL`
(CI, tests, refactor, WIP, feature map, ledger, parity, scrubber, README, workflow, Sentry, PostHog,
price, pricing, storefront, entitlement and the like) or paths and file names. It checks up to the
install block, which `release.sh` adds itself. A word list can't judge a line's meaning, so passing
it is the floor: someone still reads the notes over.

**Where it's enforced.** `release.yml`'s first job checks the `notes` input before anything is built:
a stable or beta release without notes, or any notes that fail the check, stops there (a dry run
only warns). `release.sh` checks the same before its build. A nightly may go without notes, and gets
the lines its pull requests sorted under New, Improved or Fixed in their own "Release notes" sections:
`release.yml` drafts them with `script/release-notes.py nightly --settled`, which leaves out anything
marked to settle, and checks them. When that leaves nothing, or the lines fail the check, the nightly
gets `TREK_NIGHTLY_NOTE`. The commit subjects still go to the run's log (`commits.md`, beside `notes.md`),
for whoever reads it, and nowhere users look.

**Fixing a release's notes afterwards.** The notes of a published release can be put right without
building again: edit the GitHub release's body (`gh release edit <tag> --notes-file …`, keeping its
install block), and for the newest release on a channel, its manifest's `notes` too. Download
`<channel>.json`, change `notes` (nothing else), upload it with `--clobber`, then do the same to the
release's `SHA256SUMS` line for it (`shasum -a 256 <channel>.json`), since the checksums file lists the
manifest. The manifest carries no signature of its own (each download's `.minisig` is checked), so
Trek takes the new notes at its next update check.

## Publishing

```sh
script/release.sh 0.2.0 --dry-run           # build everything, publish nothing
script/release.sh 0.2.0                      # stable
script/release.sh 0.3.0-beta.1 --channel beta
script/release.sh 0.3.0-nightly.20261002 --channel nightly
script/release.sh 0.2.1 --notes notes.md     # the notes (stable and beta need them: "Release notes")
```

What it does:

1. Checks the notes ("Release notes" above): a stable or beta release needs a `--notes` file, and any
   notes must pass the check (a dry run only warns, and says none were given).
   For a real release, fetches tags from `origin`. Checks the version (semver; stable has no pre-release
   suffix, beta / nightly carry theirs; newer than the channels' last releases as above), that the
   version tag doesn't exist, and — for a real release — a clean working tree, `gh` logged in and a stable
   code-signing identity (ad-hoc releases are refused).
2. Sets `[workspace.package] version` in `Cargo.toml` for the build (undone afterwards unless a stable
   release commits it).
3. Runs `script/bundle.sh` with `TREK_RELEASE_BUILD=1`: release build of `trek`, `trek-mcp` and `trek-apple`, icon,
   `Info.plist` (`CFBundleVersion` carries the full semver; the updater checks it; `TrekRelease` marks it
   as a release), code signing. With the `TREK_NOTARY_*` variables set (a Developer ID identity only),
   `script/notarize.sh` then notarizes the app and staples the ticket to it, before it's archived.
4. Packs `dist/Trek.app` without extended attributes into
   `dist/release/<version>/Trek-<version>-darwin-aarch64.app.tar.gz`, records its SHA-256, signs it with
   minisign (trusted comment `Trek <version> darwin-aarch64 built=<seconds>`; Trek refuses a signature
   whose trusted comment names another version, and orders releases by `built=`: "Which release is
   newer" above) and verifies the signature against `assets/update/minisign.pub`, so a
   mismatched key fails here rather than on users' machines.

   Then makes the disk image people install from, `Trek-<version>-darwin-aarch64.dmg`
   (`script/dmg.sh`): a window with Trek.app on the left, an Applications link on the right, a
   background with an arrow, "Drag Trek to Applications" and the Open Anyway path, and Trek's volume
   icon. It's built with [dmgbuild](https://github.com/dmgbuild/dmgbuild), which writes the window's
   layout (`.DS_Store`) itself, so no Finder scripting and it works on a headless runner; `dmg.sh`
   installs it into a virtualenv of its own from `script/lib/dmgbuild-requirements.txt`, pinned by
   hash (Python 3.10 or later). The layout is `script/lib/dmg-settings.py`; the background is
   `assets/dmg/background.svg`, rendered to the committed `background.png` and `background@2x.png` by
   `script/dmg-background.sh` (committed so the text doesn't depend on the build machine's fonts):
   change the icon positions and the SVG together. The image is ULFO (LZFSE; opens on macOS 10.11 and
   later). It is signed only with a Developer ID identity (and then notarized): a disk image signed by
   a certificate macOS doesn't trust is assessed when opened and refused outright, while an unsigned one
   mounts, and the app inside carries the signature that matters. The updater never downloads the
   disk image, so it has no `.minisig` and isn't in the manifest.
5. Writes `notes.md` (the `--notes` file as it is; without one, a nightly's line, or for a dry run
   a line saying none were given), `commits.md` for the log only (commit subjects since the most
   recent tag of the channel's line — the last stable tag for stable, the last version tag for beta,
   the `nightly` tag for nightly — without merges and release commits; never published) and the
   manifest `<channel>.json`:

   ```json
   { "version": "0.2.0", "notes": "- …", "pub_date": "2026-10-02T20:47:56Z",
     "platforms": { "darwin-aarch64": {
       "url": "https://github.com/dokyit/Trek/releases/download/v0.2.0/Trek-0.2.0-darwin-aarch64.app.tar.gz",
       "sha256": "…", "signature": "<the .minisig file>" } } }
   ```

   `release-notes.md` is the GitHub release's body: `notes.md`, a blank line and an **Install** block with
   one bullet per platform. The Mac bullet sends people to the disk image first (open it, drag Trek to
   Applications), gives the Open Anyway path for the first launch (left out when the release was
   notarized), and names the `.app.tar.gz` as the same app in an archive; the Windows one leads with
   the installer (`Trek-Setup-x86_64.exe`) and the SmartScreen step, and offers the zip with its folder rule
   (see "Windows" below). The wording lives in one place,
   `trek_install_block` in `script/lib/notes.sh`; `README.md`'s Install sections say the same things, so
   change them together. A `--notes` file that already has an install block (a `## Install` heading, or a
   `**Windows**:` line) keeps its own, and the log says so. Each publish replaces the body whole, so a
   beta's moving release never carries two.

6. Without `--dry-run`:
   - stable: commits `Release v<version>` on the current branch, tags `v<version>`, pushes both in
     one atomic push (both land or neither; refused pushes are retried) and creates the GitHub release
     (marked latest) with the disk image, the archive, its `.minisig`, `stable.json`, and
     `release-notes.md` as its body. Each of these finds what an earlier run did and carries on from it
     (`script/lib/release-finish.sh`; see "When a release run fails");
   - beta / nightly: records the build as a commit off the branch, tags it (`v<version>` for a beta),
     moves the channel tag to it, pushes the tags only (one atomic push, retried), and refreshes the channel's prerelease (its body
     too): archive, signature and disk image first, manifest last, then older archives and disk images
     are deleted. The branch doesn't move and the version bump is undone.

   With `--dry-run` the version bump is undone and nothing leaves the machine; the artifacts stay in
   `dist/release/<version>/`. A stable dry run (without `--target`) also rehearses the push on a
   throwaway copy of the repository: it commits the bump it built with, checks that the commit is
   only the version (what the workflow's gate asks of a resumed run, and the dry run fails if it
   isn't), and pushes it and its tag there twice.

Environment: `TREK_MINISIGN_KEY` (secret key path), `TREK_MINISIGN_PASSWORD` (its password, for a run with
no terminal; otherwise it's asked for), `TREK_RELEASE_REPO` (default `dokyit/Trek`),
`TREK_SIGN_IDENTITY`, `TREK_RELEASE_DOWNLOAD_URL` to point the manifest's archive URL somewhere else
(a staging server), and `TREK_NOTARY_KEY` / `TREK_NOTARY_KEY_ID` / `TREK_NOTARY_ISSUER` to notarize
(all three, with a Developer ID `TREK_SIGN_IDENTITY`; see "Gatekeeper and notarization").

## Publishing from anywhere

`.github/workflows/release.yml` publishes a whole release without the Mac in the loop: its macOS job runs
`release.sh` on GitHub's macOS runner, exactly as above, while its Windows `build` job runs
`release.ps1` alongside; a `publish` job then attaches the Windows half. Start it from any machine with `gh`, or with **Run workflow** on the repository's Actions
tab:

**The first time**, in this order: add the secrets (below), run a dry run, then the real run.

```sh
gh workflow run release.yml --ref main -f version=0.4.1-beta.4 -f channel=beta -f dry_run=true  # publish nothing
gh workflow run release.yml --ref main -f version=0.4.1-beta.4 -f channel=beta                  # the real thing
```

`--ref` is the branch the workflow file is on and the release is built from; without it, that is the
default branch, and the **Run workflow** button on the Actions tab
is the sure way to start it (GitHub documents `workflow_dispatch` as a default-branch feature).

Inputs: `version`, `channel` (stable, beta or nightly; stable by default), `notes` (Markdown, used as
`--notes`: required for stable and beta, and checked before anything is built, "Release notes" above;
empty for a nightly means its pull requests' own lines, or its one line; the install block is added to the release body either way;
`-F notes=@dist/release-notes/<version>.md` sends a file), `dry_run`, and the two overrides for an emergency fix, `skip_ci_check` and
`skip_beta_check` ("The beta gate" above), and `accepted_advisories` (dependency security notices to
release in spite of). Run it on the branch you release
from: a stable release commits `Release v<version>` to that branch and pushes it (as the runner's
`github-actions[bot]`, so CI doesn't run on that commit, and a protected branch would refuse the push
before anything is published), and a beta or nightly is built from its head. The macOS job and the Windows `build` job run in
parallel — the Mac about 9 minutes and Windows about 11–13 once the release-profile cache is warm
(`warm-release.yml` rebuilds it on the first push to main after a dependency changes; the
thin-LTO link of `trek.exe` alone takes ~6.5 minutes on the 4-core runner), and only the small `publish` job that merges the Windows asset
into the release waits on both. Between the macOS publish and the Windows publish, Trek on Windows
sees the new version without a Windows build and says "the Windows build is on its way"; Mac users can
update at once.

**When a release run fails**, re-run the failed jobs: `gh run rerun <run id> --failed` (or **Re-run failed jobs** on the run). A
failed macOS job's summary says what the run left on origin and GitHub and prints that command, or,
when `main` has moved on since the run started, the dispatch to start again with. A re-run finishes the
release from wherever the last one stopped:

- Nothing reaches origin until the build, signing and disk image are done. Then the `Release v<version>`
  commit and its tag go in one `git push --atomic`: both land or neither, so `main` never has the bump
  without its tag. A refused push is retried (four tries, re-reading origin each time, done as soon as
  origin has both on the commit, whoever pushed them).
- A re-run (or a new dispatch) finds a `Release v<version>` that is only the version bump on top of the
  commit it started from and carries on from it (`release-finish.sh adopt`): no second bump. A tag already
  on that commit is used as it is; a tag on any other commit, or a `main` with other work since, stops the
  run before it pushes anything.
- The gate (`ci-passed`) takes CI on the parent for exactly that commit: one parent, the message
  `Release v<version>` for the version asked for, and a diff that touches only Cargo.toml's
  `[workspace.package]` version and the workspace packages' version lines in Cargo.lock
  (`release-finish.sh is-bump`). The same goes for another version's release commit at `main`'s
  head, and for the merge that brought a release back from its branch: CI on the commit it changes
  only the version of counts (`release-finish.sh settled`). Any other commit needs its own CI pass ("The CI gate" below); `skip_ci_check` stays the
  emergency override. (The workflow's token pushes that commit, and pushes by it don't start CI.)
- A GitHub release that already exists is finished, not refused: this platform's archive, signature and
  disk image are uploaded with its entry merged into `stable.json` only if they aren't all there already,
  and a draft is published. The Windows and Intel publish jobs replace only their own files and entry, so
  they can run again too.

v0.4.11 and v0.4.61 were refused at the tag push (`! [remote rejected] v0.4.61 -> v0.4.61 (missing
necessary objects)`, v0.4.11's said `(failed)`) when the tag went up on its own right after the branch
push it points into; v0.4.12's was the same. Nothing in those depended on workflow files changing (v0.4.20 to
v0.4.55 tagged fine after workflow changes); the single atomic push carries the commit and tag in one pack.

A dry run builds, code-signs and minisigns both halves, verifies the signatures against
`assets/update/minisign.pub`, shows both manifests and SHA-256s in the run's summary, keeps the Mac disk
image as the run's `mac-dmg` artifact (a week) to open and look at, and publishes nothing: no commit,
no tag, no release. Without the code-signing secrets below it signs with a throwaway
"Trek Local Signing" that `script/signing-identity.sh` makes on the runner. Its gate reports what it
would decide without enforcing it, and its macOS job rehearses the push (above) on a copy of the
repository. A dry run does not prove the real p12, the pushes to GitHub or the release upload; the first
real run is the first time those happen.

The Windows, Intel and Linux publish jobs of a dry run each merge their platforms into the Mac's
manifest, which the macOS job hands over as the `mac-manifest` artifact (`script/lib/dry-run-manifest.sh`
stages it as one file at the artifact's top) in place of the release's; each fails when it isn't
there, rather than merging into nothing. They don't chain as a real run's do (Windows, then Intel,
then Linux, each into what the last uploaded): `script/tests/release-manifests.sh` runs that chain,
and the dry chain, on fixtures. 0.4.64-beta.1's dry run was the first to reach the Intel merge since
it was added, and found the artifact's manifest one folder down (`upload-artifact` keeps the folders
after a wildcard), which the Windows and Linux dry runs had passed over without a word.

Secrets, added once from the Mac that has `~/.trek-signing/` (repository Settings > Secrets and
variables > Actions, or `gh`):

```sh
gh secret set TREK_CODESIGN_P12 --body "$(base64 -i ~/.trek-signing/codesign.p12)"
gh secret set TREK_CODESIGN_P12_PASSWORD < ~/.trek-signing/codesign.p12.password
gh secret set TREK_MINISIGN_KEY < ~/.trek-signing/minisign.key   # already set for the Windows workflow
gh secret set TREK_MINISIGN_PASSWORD                              # if the key has a password; gh asks for it
```

The job imports the p12 into a keychain of its own on the runner (only `/usr/bin/codesign` may use the
key), signs with it, and deletes that keychain and the key files when it ends, failed or not. A real
release refuses to run without `TREK_CODESIGN_P12`: a different certificate would reset every user's
Accessibility and Screen Recording grants. `release.sh` reads the minisign password from
`TREK_MINISIGN_PASSWORD` when it's set, and asks at the terminal otherwise; on a runner (`CI` set) a key
with a password and no `TREK_MINISIGN_PASSWORD` stops the job before the build.

The minisign key is the one secret that matters most (see "Update signing key" above): anyone who can
push a workflow to this repository can read the secrets (true since the Windows workflow got the key), so
keep the repository's write access as tight as the Mac's. The key uploaded should carry a password, and
`TREK_MINISIGN_PASSWORD` should hold it: that protects the key where the secret alone leaks, not against
someone who can run a workflow, which sees both. A key without a password still signs, with
`release.sh`'s warning in the log.

PostHog, for the usage data users say yes to and their feedback (docs/PRIVACY.md), takes two repository
*variables*, not secrets: the project key ships inside the app, and can only add events.

```sh
gh variable set TREK_POSTHOG_KEY --body phc_...                       # the project's API key
gh variable set TREK_POSTHOG_HOST --body https://eu.i.posthog.com     # only for the EU cloud
```

Unset, a build still asks about usage data and sends nothing. A local `script/release.sh` compiles in
whatever `TREK_POSTHOG_KEY` its shell has.

A maintainer's own installs mark their events `"internal": true` (docs/PRIVACY.md, "Events"), so the
project's "internal and test users" filter and the dashboards "Trek: other people" and "Trek: mine"
keep them apart. Mark each machine you run Trek on once; nothing in Trek makes the file:

```sh
touch "$HOME/Library/Application Support/dev.trek.Trek/telemetry/internal"   # macOS
New-Item -Force "$env:APPDATA\trek\Trek\data\telemetry\internal"           # Windows (PowerShell)
mkdir -p ~/.local/share/trek/telemetry && touch ~/.local/share/trek/telemetry/internal   # Linux
```

For a dev run without the file, set `TREK_TELEMETRY_INTERNAL=1`. The filter, in HogQL, is
`coalesce(toString(properties.internal), '') != 'true'`, beside the install ids of machines marked before
the property existed and `distinct_id not like 'setup-test%'`.

The Mac's own way, `script/release.sh` on the Mac, works as before. Run one or the other for a release,
not both. It publishes the Apple-silicon build only, and Intel Macs then hear their build is on its way
(see "Intel Macs" to add it by hand).

### The CI gate

The release's `ci-passed` job asks `script/ci-gate.py judge <commit>` whether a completed CI run
tested exactly the code being released, and passed. Two kinds of run count:

- **A run of the commit itself**: CI on the push to `main`, or a dispatch. These always run the
  full suite.
- **The pull request's run, when nothing else reached `main` in between.** A pull request's run
  doesn't test its head commit: it tests GitHub's merge of it into `main` (`refs/pull/N/merge`).
  So every CI run records the tree it tested (`git rev-parse HEAD^{tree}`), with the run's id,
  event, head and scope, in its `tested-tree` artifact (the **Plan** job). The gate finds the
  pull requests GitHub links to the release commit (and a merge commit's second parent), reads
  each of their runs' records, and takes a run only when its record is that run's own, of that
  head, of the full suite, and of a tree equal to `git rev-parse <commit>^{tree}`. A merge (or a
  squash) of a branch whose CI ran against the `main` it landed on has exactly that tree, so a
  release dispatched right after the merge doesn't wait for CI on `main` again. When `main`
  moved after the pull request's run, the merge's tree is different code, and the run doesn't
  count: the push's own run must pass.

A run with no record (from before the gate read them), a record of another run or head, a record
that names no job that had to pass, or a run that tested only what its change touched (`scope`
other than `full`) never counts for a pull request. Nor does a run where a job the record names
(the one that wrote it, and CI result) didn't succeed, and on every run each platform's group needs
at least one job that succeeded: a run whose first job failed skips everything after it, and a
group of skipped jobs ran nothing. None of Linux's may be skipped: a full run skips none of them.

**What the gate trusts.** The record is written by the run's own workflow, from the tree it tested:
a run whose tree is the release's ran the release's own `ci.yml` and `ci-gate.py`. The gate can't
check that workflow did what it says. A pull request that changes `.github/workflows/ci.yml` or
`script/ci-*` changes what its own record means, so such a diff needs a reviewer's eyes before it
merges, as any change to what CI runs does. Tests:
`python3 script/tests/ci-gate.py` (throwaway repositories; a `main` that moved after the pull
request's run among them), run by CI's macOS job with the other script tests.

## Intel Macs

A release has two Mac builds, side by side, each with its own archive, signature, disk image and manifest
entry: `darwin-aarch64` for Apple silicon and `darwin-x86_64` for Intel. Each Trek asks the manifest for
the build of its own architecture (`update::platform_key`), so each Mac gets its own update. An Intel
build that finds itself under Rosetta on an Apple-silicon Mac (the wrong disk image, or a Mac migrated
from an Intel one) asks for `darwin-aarch64`, and so moves to the native build at its next update.

Why two builds and not one universal binary: `trek` is about 105 MB per architecture, and a universal
one would double the download and every update for everyone, nearly all of them on Apple silicon, to save
one workflow job. Thin builds also leave the Apple-silicon flow exactly as it was.

In `release.yml`, beside the `macos` job and its steps unchanged:

- The `intel` job runs alongside the others on the same kind of runner (`macos-15`, Apple silicon) and
  cross-compiles: `script/release.sh <version> --channel <channel> --target x86_64-apple-darwin --dry-run`.
  That is the normal release run, minus git and GitHub: `bundle.sh` builds with
  `--target x86_64-apple-darwin` (`TREK_TARGET`) and `MACOSX_DEPLOYMENT_TARGET=13.0` (rustc's default for
  Intel, 10.12, links a Swift library by `@rpath` and that Trek doesn't start), checks that every executable
  in the bundle is `x86_64` and looks for nothing by `@rpath`, and it is code-signed, notarized and minisigned
  the same way (same identities, same key). The Intel `trek-mcp` compiles the iPhone helper for Intel, under
  Rosetta, which the job installs if the runner lacks it. `xcrun metal` builds the same Metal library for both.
- The `publish-intel` job runs after the Windows publish, done or not (Linux's publish follows it), because two merges of one
  manifest at once would lose one. It downloads the release's `<channel>.json`, adds `darwin-x86_64`
  (`script/lib/merge-manifest.py`, which refuses another version's manifest), uploads the archive, its
  signature and the disk image, then the manifest. The Windows merge keeps entries it doesn't own too.

If the `intel` job fails, Apple silicon and Windows go out as usual and Intel Macs say "the Mac build is on
its way". **Re-run failed jobs** runs `intel` and `publish-intel` again; they replace only their own assets
and entry. The job keeps a cache of its own (`release-intel`, not warmed by `warm-release.yml`), so the first
run after a dependency changes compiles everything cold.

A dry run builds and signs it too, keeps its disk image as the `intel-build` artifact for a week, and shows
the merged manifest in the run's summary.

To build it by hand on an Apple-silicon Mac (`rustup target add x86_64-apple-darwin` once, Rosetta installed):

```sh
TREK_TARGET=x86_64-apple-darwin script/bundle.sh   # dist/Trek.app, for Intel

# Or to try it isolated: a throwaway data folder and the mock agent. macOS runs it under Rosetta by itself.
MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --profile bundle --target x86_64-apple-darwin -p trek-app --features shots
./bin/agent-cli perf launch idle --bin $CARGO_TARGET_DIR/x86_64-apple-darwin/bundle/trek
```

To add it to a release made by hand: `script/release.sh <version> --channel <channel> --target
x86_64-apple-darwin --dry-run`, then download the release's `<channel>.json`, run `script/lib/merge-manifest.py`
on it and the build's `<channel>.json`, and `gh release upload --clobber` the archive, its signature and the disk
image, then the merged manifest, as `publish-intel` does.

Rosetta runs the Intel build on Apple's GPU, so it proves the code, the bundle and the Metal library load,
not that an Intel Mac's GPU draws it right. Only a real Intel Mac can show that.

## Gatekeeper and notarization

**Releases are notarized** since 0.4.79-beta.2 (the first stable one is 0.4.80): the release
workflow signs the app and the disk image with the project's Developer ID (team
JARVVQ2RK3) and Apple notarizes both, so macOS opens a downloaded Trek without asking. Check a
release's disk image with `spctl -a -vvv -t install <dmg>` ("source=Notarized Developer ID") and
`xcrun stapler validate <dmg>`.

Without the Developer ID and notary secrets (below), a release is signed with "Trek Local Signing",
a self-signed certificate, and isn't notarized; Gatekeeper trusts only Apple-issued Developer ID
signatures that Apple has also notarized. Such a downloaded (quarantined) Trek is blocked on first
launch whatever the packaging: "Trek" Not Opened → **Done**, then **System Settings › Privacy & Security**, scroll to
**Security**, **Open Anyway** beside "Trek was blocked to protect your Mac", **Open Anyway** again and
the login password or Touch ID. Since macOS 15 the old right-click › Open shortcut no longer skips
this. The disk image's background and the release body's install block both give that path. macOS
asks only once per installed copy; updates Trek installs itself aren't quarantined and don't ask.

**What it takes:**

1. **Apple Developer Program**: a membership.
2. **Developer ID Application certificate** (the Account Holder makes it): Xcode › Settings › Accounts ›
   Manage Certificates › + › Developer ID Application, or a CSR at developer.apple.com › Certificates.
   Export it with its private key from Keychain Access as a `.p12` with a password.
3. **App Store Connect API key** for `notarytool`: App Store Connect › Users and Access › Integrations ›
   App Store Connect API › Team Keys › +, role **Developer**. Download `AuthKey_<id>.p8` (it can be
   downloaded once) and note the key ID and the issuer ID shown above the list.
4. **Secrets** (all five, or the workflow skips notarization with a warning):

   ```sh
   gh secret set TREK_DEVELOPER_ID_P12 --body "$(base64 -i DeveloperID.p12)"
   gh secret set TREK_DEVELOPER_ID_P12_PASSWORD          # gh asks for it
   gh secret set APPLE_NOTARY_KEY < AuthKey_ABCDE12345.p8
   gh secret set APPLE_NOTARY_KEY_ID --body ABCDE12345
   gh secret set APPLE_NOTARY_ISSUER_ID --body 00000000-0000-0000-0000-000000000000
   ```

With them, `release.yml`'s "Developer ID and notarization" step imports the certificate into a keychain
of its own and sets `TREK_SIGN_IDENTITY` to it, and `release.sh` does the rest:

- `script/lib/sign.sh` signs `trek`, `trek-mcp` and the bundle with the hardened runtime, a secure
  timestamp and `script/lib/hardened-runtime.entitlements` (microphone for dictation, Apple events for
  computer use; the runtime refuses both without them). Only a Developer ID switches these on; Trek
  Local Signing builds are signed exactly as before.
- The app itself (not its helpers) also gets iCloud, for phone notifications through the user's own
  iCloud (`crates/trek-app/src/icloud.rs`): `sign.sh` copies `script/lib/trek-developer-id.provisionprofile`
  into `Contents/embedded.provisionprofile` and signs with `script/lib/icloud.entitlements` instead,
  but only when the identity's certificate is the profile's and the bundle id is `dev.trek.Trek`
  (macOS refuses to start an app whose restricted entitlements no embedded profile grants).
  The profile isn't secret and is committed; it expires with the Developer ID certificate (January
  2028) and whenever the App ID's capabilities change: `node script/mac-profile.mjs` makes a new one
  through the App Store Connect API key. `TREK_ICLOUD=0` signs without it.
- `script/notarize.sh` sends the app (zipped) to Apple with `xcrun notarytool submit --wait`, staples
  the ticket to it with `xcrun stapler staple` before the archive is made (so the updater's archive
  carries it too), then does the same for the signed disk image. A rejection prints Apple's log
  (`notarytool log`) and stops the release. Each submission usually takes a few minutes.
- The install block drops the Open Anyway step, and the run's summary says "notarized and stapled".

The same works from the Mac: `TREK_SIGN_IDENTITY="Developer ID Application: … (TEAMID)"
TREK_NOTARY_KEY=~/.trek-signing/AuthKey_<id>.p8 TREK_NOTARY_KEY_ID=… TREK_NOTARY_ISSUER=…
script/release.sh <version>`.

**Switching is a one-time break for existing users**, so do it at a release that says so: a new
certificate changes Trek's designated requirement, so macOS asks again for Accessibility, Screen
Recording and the microphone, and Keychain items an earlier Trek saved (API keys, MCP tokens) can no
longer be read without the user's login password; Trek shows them as locked in Settings instead of
asking, and re-entering a key saves it afresh. After that the requirement names the team, not the
certificate, so renewing the Developer ID certificate doesn't break it again. Keep `TREK_CODESIGN_P12`
set as well: the workflow still imports it (and falls back to it if the Developer ID secrets go).

## Windows

The Mac's `release.sh` publishes first - it creates the release and its `<channel>.json`. Windows then
attaches to the same release: `.github/workflows/release-windows.yml` runs on `windows-2022` and never
creates a release itself; it fails if the tag's release doesn't exist yet. The order matters in both
directions: `release.sh` writes `<channel>.json` with only the Mac's entry, so a Mac publish (a new
beta or nightly, or a re-run of one) drops the Windows entry until the workflow runs again.

- **Stable**: publishing the `v<version>` release triggers the workflow automatically.
- **Beta / nightly**: run it by hand once the Mac's prerelease exists under the moving `beta`/`nightly`
  tag: `gh workflow run release-windows.yml -f version=0.3.0-beta.1 -f channel=beta`.
- **From `release.yml`**: it doesn't call this workflow; its own `build` and `publish` jobs run
  `script/release.ps1`, whatever the channel. A release that run
  creates raises no `release: published` event (GitHub doesn't start workflows for its own token's
  events), so a stable release isn't attached twice.

The job checks out the version's tag (`v<version>`; the moving `nightly` tag for nightlies), builds
`cargo build --release --locked -p trek-app -p trek-mcp -p trek-update` (with `-SkipTests`, so without
the `cargo test -p trek-core` smoke test), packs `Trek-<version>-windows-x86_64.zip` - flat: `trek.exe`, `trek-mcp.exe` and
`trek-update.exe`, nothing else - and signs it with the same minisign key (trusted comment `Trek
<version> windows-x86_64 built=<seconds>`). It then downloads the release's `<channel>.json`, adds or replaces the
`windows-x86_64` entry (keeping the Mac's; a version mismatch, or a manifest with no `darwin-*` entry
because the Mac hasn't published, fails the job before anything is uploaded) and uploads the zip, its
`.minisig`, the installer `Trek-Setup-x86_64.exe`, the symbols (`.pdb.zip`) and finally the manifest, with `--clobber`. On beta and nightly it also deletes the previous
build's Windows zip, as `release.sh` does for the Mac's. The merge lives in
`script/lib/release-manifest.ps1`, shared between the workflow and `script/release.ps1`;
`script/tests/release-manifest.Tests.ps1` covers it and runs in CI's Windows job.

Secrets the workflow needs (repo Settings > Secrets and variables > Actions):

- `TREK_MINISIGN_KEY`: the contents of `~/.trek-signing/minisign.key`, pasted whole (it is all ASCII).
- `TREK_MINISIGN_PASSWORD`: that key's password. minisign reads it from stdin, so a non-interactive
  runner works.

The job downloads `minisign-0.12-win64.zip` from jedisct1/minisign's GitHub release and checks it
against a pinned SHA-256 before running it; bump the version and hash together.

Local run: `pwsh script/release.ps1 0.4.0` dry-runs on a Windows machine (build, zip, sign if a key is
configured, manifest in `dist/release/0.4.0/`; nothing is uploaded). `-Publish` does what the workflow
does against the release that must already exist. `-Key`, `-PubKey` and `-Minisign` point at other keys
or binaries for testing; publishing always verifies against `assets/update/minisign.pub`. `BUILD=0`
reuses the binaries already in the release target dir for exercising the script (refused with
`-Publish`).

Windows binaries are **not Authenticode-signed** - there is no certificate yet - so SmartScreen shows a
one-time warning on first launch (**More info** > **Run anyway**). The minisign signature still gates
updates: the updater verifies it before touching the install folder. To install, the user runs `Trek-Setup-x86_64.exe`, or unzips the zip into a
folder of its own that Windows doesn't guard, such as `C:\Users\<you>\Trek` or
`%LOCALAPPDATA%\Programs\Trek` (not Documents, Desktop, Downloads or `Program Files`), and runs
`trek.exe`; `trek-update.exe` swaps the install folder on update, which is why it must stay
user-writable. Documents and Desktop look like folders the user owns, but Defender's Controlled folder
access (ransomware protection), when it's on, lets only programs it trusts write there, and judges the
`trek-update.exe` each update brings on its own.

The install line comes from `release.sh`, not from whoever writes the notes. Before that, each release's
body depended on its `--notes` file: beta.3's said "Unzip it into a folder you own (not Program Files)",
which put one install under `OneDrive\Documents`, where Controlled folder access blocked the
updater. Now every body carries the block from `trek_install_block`, and a `--notes` file that has its own
keeps it.

## Linux (a preview)

The `linux` jobs (x86_64 and Arm) build with `script/release-linux.sh --build-only` alongside the others,
and `publish-linux` joins the release last, after the Intel publish. What stops a release, or Linux's
part in it:

- **CI.** The gate (`ci-passed`) wants a CI run of the commit's code ("The CI gate") that passed on
  every platform, and asks for the jobs with "Linux" in their names by that name: one that failed, was
  cancelled or was skipped, and nothing is built. The nightly and the beta gate ask the same. A run that
  isn't enforced (a dry run, `skip_ci_check`) goes on and builds every platform; only when CI passed but
  had skipped a Linux job do the `linux` ones stop at their first step.
- **The packages open.** Each `linux` job opens what it built before handing it on: the `.deb` installed
  with apt, the AppImage and the tarball, on a virtual screen (`script/linux/open-packages.py`; tests:
  `python3 script/tests/open-packages.py`). A package passes when Trek itself logs that its main window's
  first frame is painted and which version it is (`TREK_PERF=1`), and stays up without a panic. A check
  that can't run fails. It doesn't look at the picture, and says nothing about a system other than the runner's (Ubuntu 22.04, X11), or
  about a library the package forgot to ask for, since the runner has those the build needed.
- **On clean systems.** `linux-packages.yml` finds such a library: on a pull request that changes what makes
  or opens the packages, it builds them for x86_64 (unsigned, published nowhere) and opens them on Ubuntu
  22.04, Ubuntu 24.04 and Debian 12 systems that have only what the `.deb` asks apt for. It is no part of a
  release, and doesn't try Fedora or Arch, whose users have the AppImage and the tarball.
- **The beta.** A beta without both Linux builds in its feed isn't promoted to stable (`published` in
  "The beta gate").
- **The limit.** The Mac publishes as soon as its own build is done, so a Linux build that fails after that leaves the release out without Linux (as a Windows one leaves it without Windows) until the failed jobs are run again.
- **Both or neither.** `publish-linux` runs only when both architectures built, so the release
  carries Linux whole or not at all.
- **The body.** The Mac writes the install block without Linux's bullet; `release-linux.sh --publish`
  adds it (`trek_add_linux_line`, once, after Windows') when its downloads are up, so a release
  without them doesn't offer them. A beta's body is rewritten by each Mac publish and gets it back
  from that beta's Linux publish.
- **The check.** "Every platform released" has a step for the Mac and Windows and one for Linux
  (preview). Without Linux the second is red and the first says the rest is whole. A Linux build
  that failed on its own (a runner, a download) finishes with `gh run rerun <run id> --failed`; one whose
  packages don't open needs a fix and the next release.
- **The site** shows its Linux card, marked Preview, only once the latest release has a Linux AppImage.

## Checksums, Homebrew, winget and npm

After the publish jobs, the job "Checksums and Homebrew" puts `SHA256SUMS` on the release (the
command-line installers check downloads against it) and, for a stable release, points the Homebrew
cask in dokyit/homebrew-trek at it through the `HOMEBREW_TAP_DEPLOY_KEY` deploy key. winget and npm
don't follow releases by themselves: [INSTALL.md](INSTALL.md) has each method and its steps.

## Symbols

What ships is stripped, so Trek's own frames in a freeze file (`freeze-<time>.txt`), a panic's
backtrace in the log or `crash-reports/`, and macOS's `.ips`, `.diag`, spin and hang reports are only
offsets in the binary (`??? (trek + 16286256)`, `load address 0x104c84000 + 0xcd4d64`). Each release
keeps the symbols that name them, outside the app, so it costs users nothing:

| Platform | File | Made by |
| --- | --- | --- |
| Apple silicon, Intel | `Trek-<version>-darwin-<arch>.dSYM.zip`: `trek.dSYM`, `trek-mcp.dSYM`, `trek-apple.dSYM` | rustc runs `dsymutil` on each executable before it strips it (`[profile.release]`: `debug = "line-tables-only"`, `split-debuginfo = "packed"`); `release.sh` checks each dSYM's UUID against the executable in the app and zips them |
| Linux, x86_64 and Arm | `Trek-<version>-linux-<arch>.debug.tar.gz`: `trek.debug`, `trek-mcp.debug` | `objcopy` splits them out of an unstripped build in `release-linux.sh` before the packages are made, each executable keeping a debuglink and its build ID |
| Windows | `Trek-<version>-windows-x86_64.pdb.zip`: the `.pdb` of `trek.exe`, `trek-mcp.exe`, `trek-update.exe` | the linker, as `release.ps1` builds unstripped (`CARGO_PROFILE_RELEASE_STRIP=false`; the `.exe` gains only the `.pdb`'s name); `warm-release.yml` builds the dependencies the same way |

Line tables only: function names, files and lines, inlined calls; no variables. The shipped executables
are as before, stripped (measured 2026-11-21 on Apple silicon, the same commit built both ways: `trek`
123,318,656 bytes before, 123,318,128 with symbols kept, `trek-mcp` 7,556,080 and 7,555,840; thin LTO
builds of one profile vary by more). The build pays for the line tables and `dsymutil`: the workspace
crates a release compiles over a warm dependency cache took 29% more CPU time (1,368 s to 1,765 s), and
zipping the dSYMs (113 MB for Apple silicon, 465 MB unpacked) about half a minute.

**Where they live.** On the GitHub release, beside the build they name, for good (a beta or nightly
replaces the previous build's, as it does its archives), and as the release run's artifact
`trek-symbols-<version>-<platform>` for 90 days (the most GitHub keeps one in a public repository, and
this repository's setting); a dry run's for a week. Their names end in `.dSYM.zip`, `.pdb.zip` and `.debug.tar.gz`, which
nothing that looks for a download matches: the updater reads only `<channel>.json`, and the site and the
clean-ups go by `.dmg`, `.app.tar.gz`, `-windows-x86_64.zip`, `Trek-Setup-x86_64.exe` and, for Linux,
`.AppImage` and `.deb` (Linux's own `.debug.tar.gz` ends like its tarball, which nothing downloads by
pattern). The repository
is public, so the names in them say nothing its source doesn't. The last job, "Every platform released",
fails when one is missing, without holding the update back.

**Naming a report's frames** (macOS, with Xcode's `atos` and `dwarfdump`):

```sh
./bin/agent-cli symbolicate ~/Library/Logs/Trek/freeze-2026-11-21-171439.txt
./bin/agent-cli symbolicate /Library/Logs/DiagnosticReports/trek_<date>_<host>.cpu_resource.diag
./bin/agent-cli symbolicate ~/Library/Logs/Trek/trek-2026-11-21.log         # a panic's backtrace
./bin/agent-cli symbolicate <report> --symbols dist/release/0.4.64/Trek-0.4.64-darwin-aarch64.dSYM.zip
```

It reads the version, architecture and the binary's UUID and load address from the file (a freeze file
and a panic's backtrace carry a `Trek 0.4.64 (aarch64), trek <UUID> at 0x…` line for it), fetches that
release's symbols with `gh` (the release asset, else the artifact) into `~/Library/Caches/Trek/symbols`,
refuses symbols whose UUID isn't the binary's, and prints the file with each Trek frame named, inlined
calls innermost first (`a (file.rs:12) < b (file.rs:40)`). A version from before the workflow kept
symbols says so and names nothing: a rebuild of its tag has other paths in it, so other UUIDs.

By hand: `dwarfdump --uuid` on the report's binary and the dSYM must agree, then
`atos -o trek.dSYM -arch arm64 -l <load address> <address>…` (or `-offset <offset>…`), and `c++filt` for
Rust's `_R…` names. On Windows the `.pdb` beside `trek.exe` lets WinDbg or Visual Studio name a dump's
frames.

**Linux**: `script/release-linux.sh --build-only` builds unstripped with the DWARF inside the
executables (`CARGO_PROFILE_RELEASE_STRIP=false`, `CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO=off`;
`warm-release.yml` builds the dependencies the same way), then for `trek` and `trek-mcp`, before
packing them: `objcopy --only-keep-debug`, `objcopy --strip-all` and `objcopy --add-gnu-debuglink`,
checking that the GNU build ID (Ubuntu's linker adds one; it matches a `.debug` as a UUID matches a
dSYM) is the same in both. The AppImage, .deb and tarball get the stripped ones. `trek.debug` and
`trek-mcp.debug` go into `Trek-<version>-linux-<arch>.debug.tar.gz`, on the release (publish-linux
uploads it with the packages) and as `trek-symbols-<version>-linux-<arch>`; "Every platform
released" wants it. `agent-cli symbolicate` reads Mac reports only: for a Linux one,
`addr2line -e trek.debug -f -i -C <offset>…`, or `gdb trek` with the `.debug` beside it. A freeze file
has the offsets themselves (`trek+0x52d1a4`); a panic's backtrace has addresses, whose offsets are
what's left after the load address in the line above them (`Trek 0.4.64 (x86_64), trek <build ID> at
0x…`). That build ID is `readelf -n trek.debug`'s. An innermost frame's offset is where the thread
was; the others are where a call returns to, so one less names the line of the call.

## Sentry

Crash and error reports users say yes to also go to Sentry (`<org>/trek-desktop`; what is sent: docs/PRIVACY.md, "Crash and error reports: Sentry"). Each release's reports arrive grouped by release (`0.4.79`, `0.4.80-beta.1`: the version without its `v`) and environment (the channel, compiled in from `TREK_SENTRY_ENVIRONMENT`, which the workflow sets to `inputs.channel`; any other build says `dev`).

**In the workflow.** The job "Symbols and release to Sentry" runs after the publish jobs. It downloads the `trek-symbols-<version>-*` artifacts (the dSYMs, the PDBs and the Linux `.debug` files of "Symbols" above), unpacks them and uploads them with `sentry-cli debug-files upload` (`@sentry/cli` pinned to 3.8.2 from npm), then creates the release, sets its commits from the tag's history (`set-commits --local`), finalizes it and records a deploy to the channel. It needs the repository secret `SENTRY_AUTH_TOKEN`, an organization token (Settings › Developer Settings › Organization Tokens; its `org:ci` scope covers releases and debug files). Without the secret the job says so in its summary and does nothing else. Nothing needs the job, so a failure there never holds an update back: re-run it with `gh run rerun <run> --job <id>`.

**A build of your own.** Sentry names a crash's frames from the debug file whose UUID is the binary's. For a build you made: `sentry-cli debug-files upload --org <org> --project trek-desktop --wait target/release/trek.dSYM` (with `SENTRY_AUTH_TOKEN` in the environment) before it crashes; a report that arrives first stays unnamed.

**Proving it end to end** (macOS):

```sh
CARGO_TARGET_DIR=$PWD/target TREK_SENTRY_DEV=1 TREK_SENTRY_TEST=panic \
  ./.agents/skills/verify-trek/scripts/trek-dev start --release   # build it first and upload target/shots/release/trek.dSYM to have names
```

The isolated app reports to environment `dev` whatever the profile says, and 8 seconds in logs a warning, an error and a panic, each naming `~/Projects/secret-client/notes.md`: in Sentry the error and the panic must say `~/[path]`, the panic's frames must be named, and the warning must be the error's breadcrumb. `TREK_SENTRY_TEST=abort` aborts instead: a fatal event from the "Trek Crash Reporter" process, with the crashed threads' frames (named from the dSYM) and no attachment. Resolve the test issues afterwards.

**Alerts** (set up in Sentry, mailed to the organization's owner): a new issue in the `stable` environment; an issue that comes back after it was resolved (a regression); and the crash-free session rate under 99% over an hour (every environment until `stable` has sessions; then scope it to `stable`).

## How an update installs

1. Check: on launch, then every 15 minutes by the wall clock (sleep counts) on every channel, when Trek
   comes to the front and the last check is at least 5 minutes old, and at once when the channel changes. A failed check, or a download that failed for network reasons, is retried after
   an hour; a newer version without this platform's build yet after 15 minutes; a release that doesn't
   verify waits a day. Checks go on while an update is staged and waiting for a restart: a newer release
   replaces it (the staged copy is deleted). Changing the channel keeps an update the new channel also
   offers (a stable release, on any channel; a beta, going to Nightly) and drops the rest. With automatic
   downloads off, the sidebar shows a neutral **Update** pill and the popover offers **Download**.
2. Download into a folder of its own, `updates/download-<pid>-<n>.noindex/` in Trek's data folder,
   hashing and verifying the minisign signature while streaming. A mismatch deletes the folder. Nothing
   is downloaded at all if the manifest's signature is missing or names another version. Changing the
   channel stops a download and deletes anything the old channel downloaded or staged.
3. Stage: unpack in that folder, then check the bundle id, that the version is exactly the advertised one
   and newer than the running one, and the code signature; clear quarantine. Now the sidebar shows an
   **Update** pill and Settings → Updates shows the release notes and **Restart to update**.
4. Install, when the user restarts or quits Trek. With nothing running a restart is immediate. With chats
   running (turns, sub-agents out in the background) or the iPhone app being installed, the updater says how
   many and offers **Installs when N threads finish** (the default), **Install now** (it says it stops them
   first) and **Later** (on quit). A wait goes once the last one ends and nobody is typing or has unsaved
   edits, after a countdown toast that can call it off. The install itself comes last, with the relaunch
   right behind it. Chats it cut off are offered back at the next launch, and messages not sent come back
   in their composers. If the app on disk is already at least that version (another copy of
   Trek updated it, or it was replaced by hand), nothing is installed. Otherwise: move the staged app next
   to the running one, swap the two in one `renamex_np(RENAME_SWAP)` (or two renames on volumes without
   it; if the second fails the current app is put back, and if even that fails it's left where the error
   says rather than deleted), keep the previous version in `updates/previous.noindex/` as the one backup,
   relaunch with `open -n`. If the new app can't be opened, the relaunch helper puts the version this
   install replaced back, writes the new version to `updates/skip-version` so the restored one doesn't
   install it again, and opens the restored one (never an older backup when nothing was replaced). A
   newer release is offered as usual.
5. The new version deletes download folders of Trek processes that are gone and shows "Trek updated to
   <version>". Download folders are named after their process so that a second Trek sharing the data
   folder never deletes one that's in use.

Development builds never check for, download, install or clean up updates: `cargo run`, and bundles built
with `script/bundle.sh` on its own (no `TrekRelease` key), which would otherwise swap fresh code for an
older published build. `TREK_UPDATE_LOCAL_BUNDLE=1` lets a local bundle update anyway. Neither does a copy
macOS runs translocated from Downloads, nor one in a folder Trek can't write to (a standard account with
Trek in `/Applications`): Settings → Updates says to move it to a folder you own.

### Windows

The Windows artifact is `Trek-<version>-windows-x86_64.zip` (`windows-aarch64` on Arm), listed in the
same channel manifests under the platform key `windows-x86_64`, signed the same way (trusted comment
`Trek <version> windows-x86_64 built=<seconds>`). The zip is **flat**: exactly `trek.exe`, `trek-mcp.exe` and
`trek-update.exe` (built with `cargo build --release -p trek-app -p trek-mcp -p trek-update`), nothing
else, no folder around them; assets are embedded. Trek is installed as the folder holding them, and
`trek.exe`'s version resource (`ProductVersion`, written by trek-app's `build.rs`) must be the release's
full semver, as `CFBundleVersion` is on macOS.

The steps above, with these differences:

- **Stage**: the zip unpacks into `updates\download-<pid>-<n>.noindex\stage\` and is refused unless it
  holds exactly those three files (no folders, links or other names, at most 1 GiB) and `trek.exe`'s
  version is the advertised one and newer than the running one. A refusal deletes the download folder.
- **Install**: Windows won't let Trek replace the folder it runs from. On **Restart to update** (or on
  quit) Trek starts `trek-update.exe` from the staged folder and exits. The helper waits up to a minute
  for Trek to exit (then gives up, changing nothing), brings the staged folder next to the install (a
  rename, or a copy if it's on another drive: `<install>.old-incoming-<version>`), renames the install to
  `<install>.old-<version>` and the update into its place, checks `trek.exe` is there
  and, on a restart, starts it. If any step fails, or the new Trek exits with an error in its first five
  seconds, it puts the previous folder back, starts it, and leaves `updates\install-failed`, which Trek
  shows as a toast; a new version that wouldn't start also goes into `updates\skip-version`. Renames are
  retried for about two seconds (antivirus scans hold files). The helper deletes nothing; it logs to
  `%LOCALAPPDATA%\Trek\logs\update.log` (`<TREK_DATA_DIR>\logs\update.log` when that's set).
- **After**: half a minute after it starts (the helper watches it for five seconds and may need the
  previous folder back), the new Trek deletes `<install>.old-*` (only folders holding nothing but Trek's
  files, never a link) and, at once, the download folders of Trek processes that are gone.
- **When it can't**: a `cargo` build (the exe is in a folder with `.fingerprint`), Trek in Program Files
  or WindowsApps, a folder it or its parent can't be written to, and a folder that holds anything besides
  Trek's three files (unzipped straight into Downloads, say: the whole folder is what gets replaced), or
  one that is a junction or symlink. Settings → Updates says which and what to do.
- **Ransomware protection**: inside Documents, Desktop, Pictures, Videos, Music or Favorites (where
  `SHGetKnownFolderPath` says they are, OneDrive included, and in OneDrive either way) while Controlled
  folder access is on (`EnableControlledFolderAccess` = 1 under `HKLM\SOFTWARE\Microsoft\Windows
  Defender\Windows Defender Exploit Guard\Controlled Folder Access`, or its twin under
  `HKLM\SOFTWARE\Policies\…`, which wins; both read without administrator rights) **and** Defender is
  scanning in real time (the setting enforces nothing otherwise: `DisableRealtimeMonitoring`,
  `DisableAntiSpyware` and `DisableAntiVirus`, setting and policy, aren't 1, and Windows Security's
  list of antivirus products, `HKLM\SOFTWARE\Microsoft\Security Center\Provider\Av`, has Defender on
  and no other product on beside it), Settings → Updates says to move Trek out. With real-time
  protection switched off, nothing is guarded, whatever the setting says. If any of that can't be read
  or is ambiguous (Defender passive under another antivirus, say), a refused write there decides, and
  no refused write means no blocker. A refused write
  (this, or a folder Trek can't write to) is asked again on **Check now**: Defender judges each program
  as it runs, and the user may turn it off. If the helper is still turned away (access denied bringing
  the update next to the install), its toast says the same.
- **Moving out in one click**: for ransomware protection, Program Files, a folder holding more than
  Trek's files and a folder Trek can't write to, Settings → Updates offers **Move Trek to its own
  folder** (and so does the launch toast, from a guarded folder, and the toast for an update that
  ransomware protection turned away). Reading is never refused, only writing, so Trek copies
  `trek.exe`, `trek-mcp.exe` and `trek-update.exe` to `%LOCALAPPDATA%\Programs\Trek` (an own folder
  of Trek's with nothing running from it is replaced; otherwise `Trek-2`, …), checks each copy's size
  and SHA-256 against the original, writes `relocated-from` (the old and the new folder) in the
  updates folder and starts the copy's `trek-update.exe --relaunch`, which waits for Trek to exit
  and starts the copy; then Trek quits, after agents finish their turns as for "Restart to update".
  The copy says where it runs and, on **Remove old copy**, deletes the old folder (only Trek's files
  from one that holds more); if Windows refuses it says so, the one thing left to the user. Nothing
  in the old folder is written or changed before that. `TREK_RELOCATE_TO=<folder>` sends the copy
  elsewhere (testing), `TREK_RELOCATE_KEEP=TREK_SHOT_DIR,…` lets named `TREK_*` variables follow it.
  - **Check now** stays beside the move for a block Windows may lift (ransomware protection, a
    read-only place): Defender judges each program, and the user may have told it to let Trek be.
  - **The old copy stays on Settings → Updates** (a row above the page's own status, **Remove old
    copy** / **Dismiss**), not only on the launch toast, which lasts seconds. `relocated-from` is
    read once, so the copy writes a second note, `old-copy` (old and new folder), in the updates
    folder; every launch from the new folder offers the copy again until it's removed, gone, no
    longer holds `trek.exe`, or dismissed, and opening the page looks again. Another Trek sharing the
    data folder leaves the note alone.
  - **Shortcuts**: at the copy's first launch, the `.lnk` files in the user's own Start menu
    (`%APPDATA%\Microsoft\Windows\Start Menu\Programs`, two folders deep), Desktop (one deep) and
    taskbar pins (`…\Internet Explorer\Quick Launch\User Pinned\TaskBar`) whose target is exactly the
    old `trek.exe` (any case, `\\?\` ignored) get the new `trek.exe` as target, and the new folder as
    the working folder and the new exe as the icon when those were the old copy's (an icon or folder
    the user chose stays). Nothing else is touched or made; the shortcuts every user shares
    (`ProgramData`, the public Desktop) are the administrator's. The toast and the page say how many
    changed. The Desktop is a folder ransomware protection guards, so a change there may be refused:
    they say which shortcut still starts the old copy, in words. A taskbar pin may need Explorer
    restarted (or a re-pin) before the taskbar shows the change. `trek://` follows the move by itself:
    the copy registers it at launch, as every launch does (a process with its own `TREK_DATA_DIR` or
    `TREK_SHOT_DIR` doesn't).
- **A release without this platform's build**: the manifest lists each platform's build as it's
  published, the Mac's first. A newer version with no `windows-x86_64` entry yet shows "Trek <version> is
  out; the Windows build is on its way. Check again in a while." and is checked again within the hour.

A file added to the Windows release must first be added to `TREK_FILES` (trek-core `update.rs` and
`trek-update`) in an earlier release: older versions refuse a zip, and a folder, holding a file they
don't know.

To roll back by hand on Windows: quit Trek, rename the install folder, rename `<install>.old-<version>`
back if it's still there (or unzip the previous release in its place), and write the version you left
into `skip-version` in `%APPDATA%\trek\Trek\data\updates`.

To roll back by hand: quit Trek first (a bundle replaced under a running Trek is refused its
Accessibility and Screen Recording permissions until it restarts), then

```sh
cd ~/Library/Application\ Support/dev.trek.Trek/updates
plutil -extract CFBundleVersion raw -o skip-version /Applications/Trek.app/Contents/Info.plist
mv /Applications/Trek.app /tmp/ && mv previous.noindex/Trek.app /Applications/
```

`skip-version` keeps the version you rolled back to from downloading and installing the one you left
again; a newer release is still offered. Delete the file to be offered that version again.

## Testing an update without publishing

```sh
script/release.sh 0.2.0 --dry-run
script/release.sh 0.2.1 --dry-run
OLD=dist/release/0.2.0/Trek-0.2.0-darwin-aarch64.app.tar.gz
script/update-e2e.sh $OLD dist/release/0.2.1
script/update-e2e.sh $OLD dist/release/0.2.1 --tamper checksum
script/update-e2e.sh $OLD dist/release/0.2.1 --tamper signature
```

`update-e2e.sh` unpacks the old version into `/tmp/trek-update-e2e`, serves the new release's manifest
and archive from `python3 -m http.server` on localhost, and runs the old Trek with its own `TREK_DATA_DIR`,
`TREK_BACKGROUND=1` (no focus stealing) and `TREK_UPDATE_AUTO_RESTART=1`. That last flag exists only for
this test: it restarts as soon as an update is ready instead of waiting for a click or a quit (agent turns
are still waited for). The script passes when the old version downloads, verifies, swaps itself and the
new version starts — or, with `--tamper`, when the damaged archive is refused and the app is untouched —
and then stops everything it started and deletes its folder.

On Windows, `script/update-e2e.ps1` does the same with zips, plus `-Lock`, which holds a file in the
install open so the swap fails and must roll back. Without the release key, sign test builds with a
key of your own (`fixture` makes it; Trek trusts it when built with `TREK_UPDATE_PUBKEY`):

```powershell
script/update-e2e.ps1 -NewKey $env:TEMP\trek-e2e-key      # prints the key line
$env:TREK_UPDATE_PUBKEY = '<that line>'
cargo build --release -p trek-app -p trek-mcp -p trek-update  # once at each version, copying the three .exe files out
script/update-e2e.ps1 -Pack <old exes> -Key $env:TEMP\trek-e2e-key -Out <old dir>
script/update-e2e.ps1 -Pack <new exes> -Key $env:TEMP\trek-e2e-key -Out <new dir>
script/update-e2e.ps1 <old dir>\Trek-<old>-windows-x86_64.zip <new dir>
script/update-e2e.ps1 <old zip> <new dir> -Tamper checksum
script/update-e2e.ps1 <old zip> <new dir> -Tamper signature
script/update-e2e.ps1 <old zip> <new dir> -Lock
```

The feed is `fixture serve` on 127.0.0.1 (no Python needed), and the test Trek runs from
`%TEMP%\trek-update-e2e` with its own data folder. Where several checkouts share one target folder,
each building its own `fixture.exe` into it, copy yours out and name it in `TREK_E2E_FIXTURE`. The
release builds can skip LTO (`CARGO_PROFILE_RELEASE_LTO=false`) to save time; it changes nothing the
updater does.
