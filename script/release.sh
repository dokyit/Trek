#!/bin/zsh
# Publish a Trek release on GitHub (see docs/RELEASING.md).
#
#   script/release.sh <version> [--channel stable|beta|nightly] [--notes FILE] [--dry-run]
#                               [--target x86_64-apple-darwin]
#
# Sets the version, builds and signs Trek.app (script/bundle.sh), packs it as
# Trek-<version>-darwin-<arch>.app.tar.gz (what the updater downloads), signs that with minisign,
# makes the disk image people install from, Trek-<version>-darwin-<arch>.dmg (script/dmg.sh),
# keeps the executables' symbols in Trek-<version>-darwin-<arch>.dSYM.zip (the app ships without
# them; docs/RELEASING.md, "Symbols"),
# writes the channel manifest (<channel>.json) and the release notes from --notes (stable and beta
# need a file: script/lib/notes.sh, docs/RELEASING.md "Release notes"), then tags, pushes and creates
# the GitHub release. With a Developer ID identity and the TREK_NOTARY_* variables, the app is
# notarized before it's archived and the disk image after it's made (script/notarize.sh). --dry-run
# stops before git and GitHub and puts the version back afterwards; everything it built stays in
# dist/release/<version>/.
#
# --target builds for that architecture instead of this Mac's, and <arch> in the names above and the
# manifest's platform follow it. The Intel half of a release is `--target x86_64-apple-darwin
# --dry-run`; .github/workflows/release.yml publishes what it built, adding its entry to the manifest
# the Apple-silicon run published (script/lib/merge-manifest.py; docs/RELEASING.md, "Intel Macs").
#
# Channels: stable → release v<version> (marked latest); beta / nightly → the prerelease under the
# fixed tag "beta" / "nightly", whose assets are replaced each time. Beta and nightly versions
# carry a matching pre-release suffix (0.3.0-beta.1, 0.3.0-nightly.20261002).
#
# Only a stable release moves the branch: it commits "Release v<version>" there. A beta or nightly
# is built from HEAD with the version set for the build only; the sources it was built from are
# recorded as a commit off the branch (HEAD plus the version bump) that its tags point at, and the
# working tree goes back to the workspace version. Betas are tagged v<version>; nightlies only move
# the "nightly" tag, whose message names the version. A version must be newer than the last
# release of its own channel and of the channels its users also get (beta: stable; nightly: stable
# and beta), and not older than the workspace version (the last stable).
#
# Environment:
#   TREK_MINISIGN_KEY          secret key (default ~/.trek-signing/minisign.key); one with a
#                              password is asked for it at the signing step
#   TREK_MINISIGN_PASSWORD     that password, for a run with no terminal (the release workflow)
#   TREK_RELEASE_REPO          GitHub repository (default dokyit/Trek)
#   TREK_RELEASE_DOWNLOAD_URL  where the manifest says the archive lives (default: the GitHub
#                              release); for testing against a local server
#   TREK_SIGN_IDENTITY         code-signing identity (see script/lib/sign.sh)
#   TREK_NOTARY_KEY, TREK_NOTARY_KEY_ID, TREK_NOTARY_ISSUER
#                              an App Store Connect API key (script/notarize.sh): set all three,
#                              with a Developer ID identity, and the release is notarized
set -euo pipefail
SELF=${0:A}
cd "${SELF:h}/.."
source script/lib/sign.sh
source script/lib/notes.sh
source script/lib/built.sh
source "$HOME/.cargo/env" 2>/dev/null || true

die() { echo "release: $*" >&2; exit 1; }
usage() { sed -n '2,5p' "$SELF" | sed 's/^# \{0,1\}//'; }

VERSION="" CHANNEL=stable DRY=0 NOTES_FILE="" TARGET=""
while (( $# )); do
  case $1 in
    --channel) CHANNEL=${2:-}; shift 2 ;;
    --channel=*) CHANNEL=${1#*=}; shift ;;
    --notes) NOTES_FILE=${2:-}; shift 2 ;;
    --notes=*) NOTES_FILE=${1#*=}; shift ;;
    --target) TARGET=${2:-}; shift 2 ;;
    --target=*) TARGET=${1#*=}; shift ;;
    --dry-run) DRY=1; shift ;;
    -h|--help) usage; exit 0 ;;
    -*) die "unknown option $1" ;;
    *) [[ -z $VERSION ]] || die "one version, please"; VERSION=${1#v}; shift ;;
  esac
done
[[ -n $VERSION ]] || { usage; exit 2; }
[[ $VERSION =~ '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$' ]] || die "$VERSION is not a semver version"
PRE=""; [[ $VERSION == *-* ]] && PRE=${VERSION#*-}
case $CHANNEL in
  stable) [[ -z $PRE ]] || die "stable versions have no pre-release suffix ($VERSION)" ;;
  beta|nightly) [[ $PRE == $CHANNEL* ]] || die "$CHANNEL versions look like 1.2.3-$CHANNEL.N ($VERSION)" ;;
  *) die "channel is stable, beta or nightly" ;;
esac
[[ -z $NOTES_FILE || -f $NOTES_FILE ]] || die "no notes file at $NOTES_FILE"
# The notes are for the people who use Trek (docs/RELEASING.md, "Release notes"): stable and beta
# need a notes file, and any notes file must pass the check. Checked before the build, not after
# it. A dry run only warns: it publishes nothing, and writes a line saying no notes were given.
if ! trek_require_notes "$NOTES_FILE" "$CHANNEL"; then
  (( DRY )) || die "release notes (above)"
  echo "! dry run: a real $CHANNEL release would stop here for its notes (above)" >&2
fi
# Only a dry run may name a target: a real run publishes this Mac's build as the release itself.
[[ -z $TARGET ]] || (( DRY )) || die "--target goes with --dry-run: release.yml publishes that build"
[[ -z $TARGET || $TARGET == *-apple-darwin ]] || die "--target is a Mac's ($TARGET)"

REPO=${TREK_RELEASE_REPO:-dokyit/Trek}
KEY=${TREK_MINISIGN_KEY:-$HOME/.trek-signing/minisign.key}
ARCH=$(uname -m); [[ $ARCH == arm64 ]] && ARCH=aarch64
[[ -n $TARGET ]] && ARCH=${TARGET%%-*}
PLATFORM="darwin-$ARCH"
NAME="Trek-$VERSION-$PLATFORM.app.tar.gz"
DMG_NAME="Trek-$VERSION-$PLATFORM.dmg"
# The symbols, which the app doesn't ship (docs/RELEASING.md, "Symbols"). Named so nothing that
# looks for a download takes it for one: the site and the updater go by .dmg, .app.tar.gz, .zip.
SYM_NAME="Trek-$VERSION-$PLATFORM.dSYM.zip"
if [[ $CHANNEL == stable ]]; then RELEASE_TAG="v$VERSION"; else RELEASE_TAG=$CHANNEL; fi
# Nightlies don't get a version tag of their own; they'd bury the real ones.
VERSION_TAG=""; [[ $CHANNEL != nightly ]] && VERSION_TAG="v$VERSION"
OUT="dist/release/$VERSION"

command -v minisign >/dev/null || die "minisign isn't installed (brew install minisign)"
[[ -f $KEY ]] || die "no minisign secret key at $KEY (docs/RELEASING.md)"
# Whether the key has a password: minisign's key names its KDF ("Sc", scrypt) or none (zeros).
KEY_LOCKED=$(python3 -c 'import base64,sys; l=open(sys.argv[1]).read().splitlines(); print(int(base64.b64decode(l[1])[2:4] == b"Sc"))' "$KEY" 2>/dev/null || echo 0)
# A CI runner has no terminal to ask at: fail now, not after the build.
if (( KEY_LOCKED )) && [[ -z ${TREK_MINISIGN_PASSWORD:-} && -n ${CI:-} ]]; then
  die "$KEY has a password and there's no terminal to ask for it: set TREK_MINISIGN_PASSWORD"
fi
if (( ! KEY_LOCKED )); then
  echo "! $KEY has no password: anything running as you (an agent with full access, say) can read it" >&2
  echo "  and sign updates every installed Trek accepts. Give it one: docs/RELEASING.md, \"Update signing key\"." >&2
fi
# Notarization (docs/RELEASING.md, "Gatekeeper and notarization"): all three key variables and a
# Developer ID identity, or none of it. Checked now, not after the build.
NOTARIZE=0
if [[ -n ${TREK_NOTARY_KEY:-}${TREK_NOTARY_KEY_ID:-}${TREK_NOTARY_ISSUER:-} ]]; then
  [[ -f ${TREK_NOTARY_KEY:-} && -n ${TREK_NOTARY_KEY_ID:-} && -n ${TREK_NOTARY_ISSUER:-} ]] \
    || die "notarizing takes all of TREK_NOTARY_KEY (a .p8 file), TREK_NOTARY_KEY_ID and TREK_NOTARY_ISSUER"
  trek_is_developer_id "$(trek_sign_identity)" \
    || die "Apple notarizes only what a Developer ID signed, not \"$(trek_sign_identity)\": set TREK_SIGN_IDENTITY"
  NOTARIZE=1
fi
BRANCH=$(git symbolic-ref -q --short HEAD || echo main)
if (( ! DRY )); then
  # Tags others pushed, and where the channel tags moved: the version checks below read them.
  git fetch -q --force origin 'refs/tags/*:refs/tags/*' || die "couldn't fetch tags from origin"
  [[ -z $(git status --porcelain) ]] || die "the working tree has changes; commit or stash them first"
  [[ $CHANNEL != stable ]] || git symbolic-ref -q HEAD >/dev/null || die "a stable release is committed to a branch; check one out"
  # A resumed release: when an earlier run (or a person) pushed this version's "Release v<version>"
  # on HEAD, build that commit rather than bump a second time (script/lib/release-finish.sh).
  [[ $CHANNEL != stable ]] || script/lib/release-finish.sh adopt "$VERSION" "$BRANCH"
fi
# A tag already on HEAD is a re-run finishing a release whose tag is pushed but whose GitHub release
# isn't (a run that failed after its push, or a tag a maintainer pushed); anywhere else, it's taken.
TAG_ON_HEAD=0
# (Not for --target: the same run's Apple-silicon job may have tagged this version by now.)
if [[ -n $VERSION_TAG && -z $TARGET ]] && git rev-parse -q --verify "refs/tags/$VERSION_TAG" >/dev/null; then
  [[ $(git rev-parse "refs/tags/$VERSION_TAG^{commit}") == $(git rev-parse HEAD) ]] \
    || die "tag $VERSION_TAG already exists"
  TAG_ON_HEAD=1
fi
CURRENT=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
LAST_NIGHTLY=$(git for-each-ref --format='%(contents:subject)' refs/tags/nightly | sed -n 's/^Trek //p')
# This release's own tag (on HEAD, see above) isn't an earlier release to be newer than.
RELEASED=(${(f)"$(git tag --list 'v[0-9]*')"})
(( TAG_ON_HEAD )) && RELEASED=(${RELEASED:#$VERSION_TAG})
[[ -n $TARGET ]] && RELEASED=(${RELEASED:#$VERSION_TAG})
python3 - "$CHANNEL" "$VERSION" "$CURRENT" "$LAST_NIGHTLY" "${RELEASED[@]}" <<'PY' || exit 1
import re, sys
channel, new, current, last_nightly, *tags = sys.argv[1:]
def key(v):
    core, _, pre = v.partition("-")
    nums = tuple(int(x) for x in core.split("."))
    # semver: a pre-release sorts before its release; identifiers compare numerically or lexically
    ids = tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in pre.split(".")) if pre else ()
    return (nums, 0 if pre else 1, ids)
released = [t[1:] for t in tags if re.fullmatch(r"v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?", t)]
latest = lambda vs: max(vs, key=key, default="")
floors = [("the latest stable release", latest([v for v in released if "-" not in v]))]
if channel in ("beta", "nightly"):
    floors.append(("the latest beta", latest([v for v in released if "-beta" in v])))
if channel == "nightly":
    floors.append(("the latest nightly", last_nightly))
for what, v in floors:
    if v and key(new) <= key(v):
        sys.exit(f"release: {new} isn't newer than {what} ({v}), so its users wouldn't get it")
if key(new) < key(current):
    sys.exit(f"release: {new} is older than the workspace version {current}")
PY
if (( ! DRY )); then
  gh auth status >/dev/null 2>&1 || die "gh isn't logged in"
  # macOS ties users' Accessibility / Screen Recording grants to the certificate: every release
  # must use the same one. TREK_SIGN_IDENTITY names another on purpose (a Developer ID, say).
  ID=$(trek_sign_identity)
  [[ $ID == "Trek Local Signing" || ( -n ${TREK_SIGN_IDENTITY:-} && $ID != "-" ) ]] \
    || die "releases are signed with \"Trek Local Signing\", not \"$ID\"; run script/signing-identity.sh (or import ~/.trek-signing/codesign.p12 from the Mac that has it)"
fi

# When the code being released was committed: compiled in, and signed into the trusted comment
# below, for the updater to order releases by (script/lib/built.sh).
TREK_BUILT=$(trek_built) || die "can't tell when HEAD's code was committed"
export TREK_BUILT
echo "• built from code committed $(date -u -r "$TREK_BUILT" +%Y-%m-%dT%H:%M:%SZ) (TREK_BUILT=$TREK_BUILT)"

# ---------- version ----------
# The bump is undone on exit unless a stable release committed it to the branch.
BACKUP=$(mktemp -d) COMMITTED=0
cp Cargo.toml Cargo.lock "$BACKUP/"
finish() {
  (( COMMITTED )) || cp "$BACKUP/Cargo.toml" "$BACKUP/Cargo.lock" .
  rm -rf "$BACKUP"
}
trap finish EXIT
# Interrupted (Ctrl-C, a killed build): exit, so the EXIT trap still puts the version back.
trap 'exit 130' INT TERM HUP
if [[ $VERSION != "$CURRENT" ]]; then
  echo "• version $CURRENT → $VERSION"
  sed -i '' '/^\[workspace\.package\]/,/^\[/s/^version = ".*"/version = "'"$VERSION"'"/' Cargo.toml
fi

# ---------- build ----------
# Marked as a release: only these replace themselves with newer releases.
TREK_RELEASE_BUILD=1 TREK_TARGET=$TARGET script/bundle.sh
[[ $(trek_sign_identity) == "Trek Local Signing" || -n ${TREK_SIGN_IDENTITY:-} ]] \
  || echo "! signed with \"$(trek_sign_identity)\": fine for a dry run, refused for a real release"
# Before the archive is made: the stapled ticket is part of what the updater downloads.
if (( NOTARIZE )); then
  script/notarize.sh dist/Trek.app
else
  echo "• not notarized (no TREK_NOTARY_* key): macOS asks once, Privacy & Security › Open Anyway"
fi

# ---------- archive, checksum, signature ----------
rm -rf "$OUT"; mkdir -p "$OUT"

# ---------- symbols ----------
# The app's Rust executables are stripped; rustc's dsymutil kept their symbols first, in a .dSYM
# beside each in the target dir ([profile.release] in Cargo.toml). Each must carry the UUID of
# the executable in the app, or it would name the wrong code. trek-phone-helper (Swift) has none.
BIN_DIR=${CARGO_TARGET_DIR:-target}${TARGET:+/$TARGET}/release
SYMS=$(mktemp -d)
for exe in trek trek-mcp trek-apple; do
  dsym="$BIN_DIR/$exe.dSYM"
  in_app="dist/Trek.app/Contents/MacOS/$exe"
  [[ $exe != trek-apple ]] || in_app="dist/Trek.app/Contents/Helpers/Trek Bots.app/Contents/MacOS/$exe"
  [[ -d $dsym ]] || die "no $dsym: the release profile keeps line tables for rustc to put there (Cargo.toml)"
  want=$(dwarfdump --uuid "$in_app" | awk '{print $2}')
  have=$(dwarfdump --uuid "$dsym" | awk '{print $2}')
  [[ -n $want && $want == "$have" ]] || die "$dsym has UUID ${have:-none}, but the app's $exe is ${want:-none}"
  # Cargo's $exe.dSYM is a link to the one in deps/.
  ditto "${dsym:A}" "$SYMS/$exe.dSYM"
  echo "• $exe.dSYM  $want"
done
(cd "$SYMS" && zip -qry -X "$OLDPWD/$OUT/$SYM_NAME" trek.dSYM trek-mcp.dSYM trek-apple.dSYM)
rm -rf "$SYMS"
echo "• $SYM_NAME  $(du -h "$OUT/$SYM_NAME" | cut -f1)"
# One pass over the app: tee writes the compressed stream to the archive while shasum hashes
# the same bytes, so the file isn't read a second time for the checksum. pigz compresses on
# every core; gzip is the fallback.
GZ=gzip; (( $+commands[pigz] )) && GZ=pigz
SHA=$(COPYFILE_DISABLE=1 tar --no-mac-metadata --no-xattrs -cf - -C dist Trek.app \
  | "$GZ" -c | tee "$OUT/$NAME" | shasum -a 256 | cut -d' ' -f1)
# The trusted comment is signed too; the updater requires it to name this version, and orders
# releases by when their code was committed (built=, script/lib/built.sh).
if (( KEY_LOCKED )) && [[ -n ${TREK_MINISIGN_PASSWORD:-} ]]; then
  # No terminal on a CI runner: minisign reads the password from stdin. print is a builtin, so
  # the password never shows in a process list.
  echo "• signing with $KEY (password from TREK_MINISIGN_PASSWORD)"
  print -r -- "$TREK_MINISIGN_PASSWORD" | minisign -S -s "$KEY" -m "$OUT/$NAME" -x "$OUT/$NAME.minisig" -t "Trek $VERSION $PLATFORM built=$TREK_BUILT" >/dev/null
elif (( KEY_LOCKED )); then
  echo "• signing with $KEY (its password, please)"
  minisign -S -s "$KEY" -m "$OUT/$NAME" -x "$OUT/$NAME.minisig" -t "Trek $VERSION $PLATFORM built=$TREK_BUILT" >/dev/null
else
  minisign -S -s "$KEY" -m "$OUT/$NAME" -x "$OUT/$NAME.minisig" -t "Trek $VERSION $PLATFORM built=$TREK_BUILT" </dev/null >/dev/null
fi
minisign -V -q -p assets/update/minisign.pub -m "$OUT/$NAME" -x "$OUT/$NAME.minisig" \
  || die "$KEY doesn't match assets/update/minisign.pub; Trek would refuse this release"
echo "• $NAME  sha256 $SHA  (signature verified with assets/update/minisign.pub)"

# ---------- disk image ----------
# What people install from: the same app, in a window that shows where to drag it. The updater
# never downloads it, so it has no minisig.
script/dmg.sh dist/Trek.app "$OUT/$DMG_NAME"
if (( NOTARIZE )); then
  script/notarize.sh "$OUT/$DMG_NAME"
fi

# ---------- notes ----------
# script/lib/notes.sh: notes.md (the changes: the manifest's notes) and release-notes.md (those, plus
# the install block: the GitHub release's body).
TREK_NOTARIZED=$NOTARIZE trek_write_notes "$NOTES_FILE" "$VERSION" "$CHANNEL" "$OUT"

# ---------- manifest ----------
BASE=${TREK_RELEASE_DOWNLOAD_URL:-https://github.com/$REPO/releases/download/$RELEASE_TAG}
python3 - "$VERSION" "$PLATFORM" "${BASE%/}/$NAME" "$SHA" "$OUT/$NAME.minisig" "$OUT/notes.md" > "$OUT/$CHANNEL.json" <<'PY'
import datetime, json, sys
version, platform, url, sha, sig_path, notes_path = sys.argv[1:7]
print(json.dumps({
    "version": version,
    "notes": open(notes_path).read().strip(),
    "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "platforms": {platform: {"url": url, "sha256": sha, "signature": open(sig_path).read()}},
}, indent=2))
PY
echo "• $OUT/$CHANNEL.json → ${BASE%/}/$NAME"

ASSETS=("$OUT/$DMG_NAME" "$OUT/$NAME" "$OUT/$NAME.minisig" "$OUT/$SYM_NAME" "$OUT/$CHANNEL.json")
if (( DRY )); then
  # A stable dry run rehearses the push against a throwaway copy of the repository: the "Release
  # v<version>" commit of what it built, the check the workflow's gate makes of it, the atomic push
  # and a second push finding it done. Nothing leaves the machine.
  [[ $CHANNEL != stable || -n $TARGET ]] || script/lib/release-finish.sh rehearse "$VERSION" "$BRANCH"
  echo "• dry run: built $OUT; not committing, tagging, pushing or publishing. Would publish:"
  echo "    $REPO release $RELEASE_TAG ($CHANNEL): ${(j:, :)${ASSETS[@]:t}}"
  exit 0
fi

# The last look before anyone gets it: a security notice may have come out while this was built. The
# release workflow asks as it starts, too (docs/RELEASING.md, "Security notices").
python3 script/audit.py || die "a dependency has a security notice, or nobody could be asked (above); nothing is published by this run. \
Update the dependency, or name the notice: accepted_advisories on the workflow, TREK_ACCEPTED_ADVISORIES here"

# ---------- publish ----------
# Everything up to here can fail and leave nothing behind. From here on each step finds what an
# earlier run already did and carries on from it (script/lib/release-finish.sh), so re-running a
# failed run finishes the release rather than stranding it.
if [[ $CHANNEL == stable ]]; then
  # The workspace version moves with stable releases only. (Already moved: a resumed run on the
  # bump an earlier run pushed.)
  if [[ $VERSION != "$CURRENT" ]]; then
    git add Cargo.toml Cargo.lock
    git commit -q -m "Release v$VERSION"
    # The workflow's gate takes CI on the parent for exactly this commit, should the run be resumed.
    script/lib/release-finish.sh is-bump HEAD "$VERSION" >/dev/null \
      || echo "! the release commit changes more than the version: a resumed run needs skip_ci_check" >&2
  fi
  COMMITTED=1
  # The commit and its tag, in one atomic push, retried: both land or neither.
  script/lib/release-finish.sh push "$VERSION" "$BRANCH"
  script/lib/release-finish.sh github "$VERSION" "$OUT/release-notes.md" "${ASSETS[@]}"
else
  # What was built, as a commit off the branch: HEAD's tree with the bumped Cargo.toml and
  # Cargo.lock. Its tags keep it; the branch and the working tree stay at the workspace version.
  INDEX=$(mktemp)
  GIT_INDEX_FILE=$INDEX git read-tree HEAD
  GIT_INDEX_FILE=$INDEX git update-index --add Cargo.toml Cargo.lock
  TREE=$(GIT_INDEX_FILE=$INDEX git write-tree)
  rm -f "$INDEX"
  BUILT=HEAD
  [[ $TREE == $(git rev-parse 'HEAD^{tree}') ]] || BUILT=$(git commit-tree "$TREE" -p HEAD -m "Release v$VERSION")
  TAGS=()
  if [[ -n $VERSION_TAG ]]; then
    git tag -a "$VERSION_TAG" -m "Trek $VERSION" "$BUILT"
    TAGS+=("refs/tags/$VERSION_TAG")
  fi
  # The channel tag moves to the build, its message naming the version (the next release's
  # checks read it); the release keeps its URL and swaps its assets: the archive first, the
  # manifest that points at it last, then older archives go.
  git tag -f -a "$CHANNEL" -m "Trek $VERSION" "$BUILT"
  # Both tags in one atomic push (only the channel tag forced), retried when refused: an attempt
  # that landed after all makes the next one "up to date".
  for attempt in 1 2 3 4; do
    git push --atomic origin "${TAGS[@]}" "+refs/tags/$CHANNEL" && break
    (( attempt < 4 )) || die "pushing ${TAGS[*]} refs/tags/$CHANNEL was refused 4 times; nothing is published yet"
    echo "• the push was refused (attempt $attempt of 4); trying again in $(( 5 * attempt ))s"
    sleep $(( 5 * attempt ))
  done
  if gh release view "$CHANNEL" --repo "$REPO" >/dev/null 2>&1; then
    gh release upload "$CHANNEL" --repo "$REPO" --clobber "$OUT/$NAME" "$OUT/$NAME.minisig" "$OUT/$DMG_NAME" "$OUT/$SYM_NAME"
    gh release upload "$CHANNEL" --repo "$REPO" --clobber "$OUT/$CHANNEL.json"
    # The body is replaced whole from release-notes.md, never appended to: the install block is
    # there once, whatever the earlier builds' bodies said.
    gh release edit "$CHANNEL" --repo "$REPO" --prerelease --title "Trek $VERSION ($CHANNEL)" --notes-file "$OUT/release-notes.md"
    # Older builds' symbols go too; the release workflow's artifacts keep them for 90 days.
    for asset in ${(f)"$(gh release view "$CHANNEL" --repo "$REPO" --json assets --jq '.assets[].name')"}; do
      if [[ ( $asset == Trek-*.app.tar.gz* || $asset == Trek-*-darwin-*.dmg || $asset == Trek-*-darwin-*.dSYM.zip ) \
            && $asset != "$NAME" && $asset != "$NAME.minisig" && $asset != "$DMG_NAME" && $asset != "$SYM_NAME" ]]; then
        gh release delete-asset "$CHANNEL" "$asset" --repo "$REPO" -y
      fi
    done
  else
    gh release create "$CHANNEL" --repo "$REPO" --verify-tag --prerelease \
      --title "Trek $VERSION ($CHANNEL)" --notes-file "$OUT/release-notes.md" "${ASSETS[@]}"
  fi
fi
echo "• published Trek $VERSION on $CHANNEL: https://github.com/$REPO/releases/tag/$RELEASE_TAG"
