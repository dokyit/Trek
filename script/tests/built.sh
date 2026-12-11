#!/usr/bin/env bash
# Tests for script/lib/built.sh: when the code a release is built from was committed, which the
# updater orders releases by. Runs against a throwaway repository with the Mac's bash 3.2:
#
#   bash script/tests/built.sh
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fails=0
same() { # what, actual, expected
  if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: got '$2', wanted '$3'"; fails=$((fails + 1)); fi
}
built() { (cd "$WORK/repo" && unset TREK_BUILT && . "$ROOT/script/lib/built.sh" && trek_built) 2>/dev/null || echo failed; }

git init -q "$WORK/repo"
commit() { # subject, committer time
  (cd "$WORK/repo" && echo "$1" >> f && git add f \
    && GIT_AUTHOR_DATE="@$2 +0000" GIT_COMMITTER_DATE="@$2 +0000" \
       git -c user.name=t -c user.email=t@example.invalid commit -q -m "$1")
}

commit "Merge pull request #1 from someone/feature" 1797026580
same "the commit being released" "$(built)" 1797026580

# A beta's or nightly's tag commit, and a stable release's bump, only set the version: the code is
# its parent's, so a beta's commit released as stable says the same time as the beta.
commit "Release v0.4.81-beta.2" 1797030000
same "a release commit counts as the code under it" "$(built)" 1797026580
commit "Release v0.4.81" 1797040000
same "and two of them" "$(built)" 1797026580

commit "Merge pull request #2 from someone/later" 1797050000
same "later code" "$(built)" 1797050000

same "TREK_BUILT already worked out is kept" \
  "$(cd "$WORK/repo" && TREK_BUILT=42 && . "$ROOT/script/lib/built.sh" && trek_built)" 42
same "a TREK_BUILT that isn't seconds is refused" \
  "$(cd "$WORK/repo" && TREK_BUILT=soon && . "$ROOT/script/lib/built.sh" && trek_built 2>/dev/null || echo failed)" failed
same "no history to tell from is refused" \
  "$(cd "$WORK" && unset TREK_BUILT && . "$ROOT/script/lib/built.sh" && GIT_DIR=/nonexistent trek_built 2>/dev/null || echo failed)" failed

[ "$fails" = 0 ] || { echo "$fails failed"; exit 1; }
echo "all passed"
