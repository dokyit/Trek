#!/bin/sh
# The iPhone app's version (CFBundleShortVersionString): the newest Trek release the checkout
# contains, as x.y.z, never older than the workspace's version in Cargo.toml.
#
# Cargo.toml holds the last stable release while main moves on: a beta's tag (v0.4.79-beta.2) sits
# on a release commit of its own whose parent is main's head at the time, so a build from main
# after it still said 0.4.78. A tag counts when it, or its parent, is in HEAD's history; a
# pre-release's suffix is dropped (App Store Connect takes only numbers: 0.4.79-beta.2 is 0.4.79).
#
#   ios/scripts/app-version.sh [repo]      prints e.g. 0.4.79
#
# TREK_APP_VERSION=x.y.z overrides it, for an App Store version ahead of the desktop's releases
# (the store refuses a build of a version it has already approved: 0.4.80 shipped while main
# still said 0.4.80). testflight.sh hands it to the app's build phase too.
#
# docs: ios/README.md, "Version and build".
set -eu
ROOT="${1:-$(cd "$(dirname "$0")/../.." && pwd)}"

if [ -n "${TREK_APP_VERSION:-}" ]; then
  if printf '%s\n' "$TREK_APP_VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
    echo "$TREK_APP_VERSION"
    exit 0
  fi
  echo "app-version: TREK_APP_VERSION must be x.y.z, not $TREK_APP_VERSION" >&2
  exit 1
fi

numeric() { printf '%s\n' "$1" | sed -n 's/^v\{0,1\}\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\).*/\1/p'; }

CARGO="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
BEST="$(numeric "$CARGO")"

# Newest first; the first one HEAD contains (or whose parent it contains) is the newest release
# in this build. Thirty is plenty: older ones are below Cargo.toml's anyway.
for TAG in $(git -C "$ROOT" tag --list 'v[0-9]*' --sort=-v:refname 2>/dev/null | head -30); do
  if git -C "$ROOT" merge-base --is-ancestor "$TAG" HEAD 2>/dev/null ||
     git -C "$ROOT" merge-base --is-ancestor "$TAG^" HEAD 2>/dev/null; then
    FOUND="$(numeric "$TAG")"
    if [ -n "$FOUND" ]; then
      # The larger of the two (sort -V orders x.y.z numerically).
      BEST="$(printf '%s\n%s\n' "$BEST" "$FOUND" | sed '/^$/d' | sort -V | tail -1)"
    fi
    break
  fi
done

if [ -z "$BEST" ]; then
  echo "app-version: no version in $ROOT/Cargo.toml or its tags" >&2
  exit 1
fi
echo "$BEST"
