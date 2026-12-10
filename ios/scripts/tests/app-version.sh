#!/bin/zsh
# Tests for ios/scripts/app-version.sh: the version the iPhone app is stamped with, in a throwaway
# repo shaped as Trek's releases leave main (a stable tag on main, a beta's tag on a release commit
# of its own whose parent is main). macOS and Linux:
#
#   zsh ios/scripts/tests/app-version.sh
set -u
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
SCRIPT="$ROOT/ios/scripts/app-version.sh"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fails=0
g() { git -C "$WORK" -c user.email=test@example.invalid -c user.name=test "$@" >/dev/null 2>&1; }
check() { # name, want
  local got; got=$(sh "$SCRIPT" "$WORK" 2>&1)
  if [ "$got" = "$2" ]; then echo "ok   $1"; else echo "FAIL $1: want $2, got $got"; fails=$((fails + 1)); fi
}

g init
printf '[workspace.package]\nversion = "0.4.78"\n' > "$WORK/Cargo.toml"
g add Cargo.toml; g commit -m "Release v0.4.78"; g tag v0.4.78
check "at the stable tag" 0.4.78
g commit --allow-empty -m "a merge"
MAIN=$(git -C "$WORK" rev-parse HEAD)
check "main after stable, no beta" 0.4.78
# A beta: main's head with only the version changed, on a commit of its own.
g checkout -b release
printf '[workspace.package]\nversion = "0.4.79-beta.2"\n' > "$WORK/Cargo.toml"
g commit -am "Release v0.4.79-beta.2"; g tag v0.4.79-beta.2
check "at the beta's tag (numbers only)" 0.4.79
g checkout "$MAIN"
check "main at the beta's parent" 0.4.79
g commit --allow-empty -m "another merge"
check "main after the beta" 0.4.79
# A tag this checkout doesn't contain is ignored.
g checkout -b later; g commit --allow-empty -m "Release v0.5.0"; g tag v0.5.0
g commit --allow-empty -m "past it"; g checkout "$MAIN"
check "a newer release elsewhere" 0.4.79
# No tags at all: Cargo.toml's.
rm -rf "$WORK/.git"; g init
check "no git history" 0.4.78
# An App Store version ahead of the desktop's releases.
TREK_APP_VERSION=0.4.81 check "TREK_APP_VERSION overrides" 0.4.81
if TREK_APP_VERSION=0.4.81-beta.1 sh "$SCRIPT" "$WORK" >/dev/null 2>&1; then
  echo "FAIL a TREK_APP_VERSION that isn't x.y.z is refused"; fails=$((fails + 1))
else echo "ok   a TREK_APP_VERSION that isn't x.y.z is refused"; fi

[ $fails = 0 ] && echo "all passed" || { echo "$fails failed"; exit 1; }
