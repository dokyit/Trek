#!/usr/bin/env bash
# Tests for script/lib/notes.sh, the notes script/release.sh writes and the check every release's
# notes pass. Each case runs trek_write_notes in a throwaway git repository (or on a --notes file)
# and diffs what it wrote against the fixtures in script/tests/fixtures/notes/, or runs
# trek_check_notes / trek_require_notes on a fixture and looks at what it said. Runs on the Mac and under Git Bash:
#
#   bash script/tests/release-notes.sh
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
FIX="$ROOT/script/tests/fixtures/notes"
# shellcheck source=script/lib/notes.sh
. "$ROOT/script/lib/notes.sh"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fails=0

check() { # actual, expected, what
  if diff -u "$2" "$1" > "$WORK/diff"; then
    echo "ok    $3"
  else
    echo "FAIL  $3"
    cat "$WORK/diff"
    fails=$((fails + 1))
  fi
}

ensure() { # what, command...: passes when the command does
  what=$1
  shift
  if "$@"; then
    echo "ok    $what"
  else
    echo "FAIL  $what"
    fails=$((fails + 1))
  fi
}

# A body has one install block and one Windows bullet, however often it was written.
one_block() { # file
  [ "$(grep -c '^## Install' "$1")" -eq 1 ] && [ "$(grep -c '^- \*\*Windows\*\*:' "$1")" -eq 1 ]
}

# A repository with two release tags and a "Release v" commit, which the notes leave out. The
# dates are fixed and distinct: the tags sort by when their commits were made.
REPO="$WORK/repo"
git init -q "$REPO"
cd "$REPO"
git config user.name "release notes test"
git config user.email "test@example.invalid"
commit() { # subject, date
  GIT_AUTHOR_DATE="$2" GIT_COMMITTER_DATE="$2" git -c commit.gpgsign=false commit -q --allow-empty -m "$1"
}
commit "Old change" 2026-10-01T10:00:00Z
git tag v0.1.0
commit "Fix the thing" 2026-10-02T10:00:00Z
git tag v0.2.0-beta.1
commit "Release v0.2.0" 2026-10-03T10:00:00Z
commit "Add the other thing" 2026-10-04T10:00:00Z
commit "Tidy the notes" 2026-10-05T10:00:00Z

# No notes file. A nightly gets its own line; a beta or stable one (which only a dry run gets this
# far with: trek_require_notes stops a real one) says none were given. Neither is ever the commit
# log: that goes to commits.md, the run's record, and nowhere a user sees.
out="$WORK/no-notes-beta"; mkdir "$out"
trek_write_notes "" 0.2.0-beta.2 beta "$out"
ensure "no notes, beta: the no-notes line, not the commits" grep -qx -- "$TREK_NO_NOTES" "$out/notes.md"
ensure "no notes, beta: notes.md is that one line" [ "$(wc -l < "$out/notes.md")" -eq 1 ]
check "$out/release-notes.md" "$FIX/no-notes-beta.release-notes.md" "no notes, beta: the release body is that line and the install block"
ensure "no notes, beta: one install block" one_block "$out/release-notes.md"
no_commits() { ! grep -q -e 'Tidy the notes' -e 'Add the other thing' "$@"; }
ensure "no notes, beta: no commit subject in notes.md or the body" no_commits "$out/notes.md" "$out/release-notes.md"
check "$out/commits.md" "$FIX/auto-beta.commits.md" "commits.md, beta: since the last tag, release commit left out"

out="$WORK/no-notes-nightly"; mkdir "$out"
trek_write_notes "" 0.2.0-nightly.20261006 nightly "$out" > /dev/null
ensure "no notes, nightly: the nightly line" grep -qx -- "$TREK_NIGHTLY_NOTE" "$out/notes.md"
ensure "no notes, nightly: no commit subject in notes.md or the body" no_commits "$out/notes.md" "$out/release-notes.md"

# Stable's record: since the newest tag that isn't a prerelease, so the beta's commits are in too.
out="$WORK/auto-stable"; mkdir "$out"
trek_write_notes "" 0.2.0 stable "$out" > /dev/null
check "$out/commits.md" "$FIX/auto-stable.commits.md" "commits.md, stable: since v0.1.0, the beta's commit included"

# "In short", the update card's lines: first, once, five at most, each one short line.
short_notes() { # the section's text, then the rest of the file
  printf '%s\n\n## New\n- Boards: draw on one.\n' "$1" > "$WORK/short.md"
  trek_check_notes "$WORK/short.md" 2> "$WORK/short.err"
}
refuses() { # what it says, command...
  says=$1
  shift
  ! "$@" && grep -q -- "$says" "$WORK/short.err"
}
five=$(printf '## In short\n'; for n in 1 2 3 4 5; do printf -- '- Line %s\n' "$n"; done)
ensure "in short: five lines pass" short_notes "$five"
ensure "in short: a sixth doesn't" refuses "at most five" short_notes "$five
- Line 6"
ensure "in short: a long line doesn't" refuses "at most 80" short_notes "## In short
- $(printf 'x%.0s' $(seq 81))"
ensure "in short: a line of two doesn't" refuses "is one line" short_notes "## In short
- One
  and more"
ensure "in short: an empty one doesn't" refuses "has no lines" short_notes "## In short"
ensure "in short: internal words don't" refuses "internal" short_notes "## In short
- A refactor"
ensure "in short: it comes first" refuses "comes first" short_notes "## Fixed
- A thing

## In short
- One"
printf '## In short\n- One\n' > "$WORK/short.md"
only_short() { ! trek_check_notes "$WORK/short.md" 2> "$WORK/short.err" && grep -q "no notes" "$WORK/short.err"; }
ensure "in short: it isn't the notes by itself" only_short

# A --notes file goes into notes.md unchanged.
out="$WORK/notes-file"; mkdir "$out"
trek_write_notes "$FIX/notes-without-block.md" 0.2.0-beta.2 beta "$out"
check "$out/notes.md" "$FIX/notes-without-block.md" "--notes file: copied as it is"
check "$out/release-notes.md" "$FIX/notes-without-block.release-notes.md" "--notes file without a block: the body gets the install block"
ensure "--notes file without a block: one install block" one_block "$out/release-notes.md"

# A --notes file that has its own block (the heading, or the old Windows line): the body is the
# file, and the log line says the block was kept.
out="$WORK/notes-with-block"; mkdir "$out"
trek_write_notes "$FIX/notes-with-block.md" 0.2.0-beta.2 beta "$out" > "$WORK/with-block.log"
check "$out/notes.md" "$FIX/notes-with-block.md" "--notes file with a block: notes.md copied as it is"
check "$out/release-notes.md" "$FIX/notes-with-block.md" "--notes file with a block: the body is the file, no second block"
ensure "--notes file with a block: one install block" one_block "$out/release-notes.md"
ensure "--notes file with a block: the log says it was kept" grep -q 'kept' "$WORK/with-block.log"

out="$WORK/notes-with-windows-line"; mkdir "$out"
trek_write_notes "$FIX/notes-with-windows-line.md" 0.2.0-beta.2 beta "$out" > /dev/null
check "$out/release-notes.md" "$FIX/notes-with-windows-line.md" "--notes file with the old Windows line: the body is the file, no block added"

# The Mac's bullet sends people to the disk image first, the archive after it, and says how to
# get past Gatekeeper; a notarized release has no such step to explain.
dmg_first() { # file
  mac=$(grep '^- \*\*macOS\*\*' "$1")
  dmg=${mac%%darwin-aarch64.dmg*}
  tar=${mac%%darwin-aarch64.app.tar.gz*}
  [ "$dmg" != "$mac" ] && [ "$tar" != "$mac" ] && [ ${#dmg} -lt ${#tar} ]
}
out="$WORK/no-notes-beta"
ensure "install block: the disk image comes before the archive" dmg_first "$out/release-notes.md"
ensure "install block, not notarized: the Open Anyway path" \
  grep -q 'System Settings › Privacy & Security\*\* scroll to \*\*Security\*\*, click \*\*Open Anyway\*\*' "$out/release-notes.md"
out="$WORK/notarized"; mkdir "$out"
TREK_NOTARIZED=1 trek_write_notes "$FIX/notes-without-block.md" 0.2.0-beta.2 beta "$out" > /dev/null
ensure "install block, notarized: the disk image comes before the archive" dmg_first "$out/release-notes.md"
no_open_anyway() { ! grep -q 'Open Anyway' "$1"; }
ensure "install block, notarized: no Open Anyway step" no_open_anyway "$out/release-notes.md"
ensure "install block, notarized: one install block" one_block "$out/release-notes.md"

# Linux's bullet joins the body only when its downloads do (script/release-linux.sh): the Mac's
# body has none, and adding it puts it after Windows' once, however often it's added.
linux_count() { grep -c '^- \*\*Linux\*\*' "$1" || true; }
out="$WORK/no-notes-beta"
ensure "install block: no Linux bullet until Linux publishes" [ "$(linux_count "$out/release-notes.md")" -eq 0 ]
trek_add_linux_line "$out/release-notes.md" 0.2.0-beta.2 > "$WORK/with-linux.md"
trek_add_linux_line "$WORK/with-linux.md" 0.2.0-beta.2 > "$WORK/with-linux-twice.md"
ensure "Linux bullet: added once" [ "$(linux_count "$WORK/with-linux-twice.md")" -eq 1 ]
ensure "Linux bullet: right after Windows'" sh -c "grep -A1 '^- \*\*Windows\*\*' '$WORK/with-linux.md' | grep -q '^- \*\*Linux\*\* (a preview'"
ensure "Linux bullet: the .deb named with the release version" grep -q 'trek_0.2.0-beta.2_amd64.deb' "$WORK/with-linux.md"
ensure "Linux bullet: the rest of the body kept" sh -c "grep -v '^- \*\*Linux\*\*' '$WORK/with-linux.md' | diff -q - '$out/release-notes.md' > /dev/null"
printf -- '- Only notes, no block' > "$WORK/bare.md"
trek_add_linux_line "$WORK/bare.md" 0.2.0 > "$WORK/bare-linux.md"
ensure "Linux bullet: a body without Windows' gets it at the end" sh -c "tail -1 '$WORK/bare-linux.md' | grep -q '^- \*\*Linux\*\*' && head -1 '$WORK/bare-linux.md' | grep -qx -- '- Only notes, no block'"

# Nothing since the last tag: commits.md is empty, and still nothing of it reaches the notes.
git tag v0.2.1
out="$WORK/maintenance"; mkdir "$out"
trek_write_notes "" 0.2.1-beta.1 beta "$out" > /dev/null
ensure "commits.md, nothing new: empty" [ ! -s "$out/commits.md" ]
ensure "no notes, nothing new: still the no-notes line" grep -qx -- "$TREK_NO_NOTES" "$out/notes.md"

# trek_check_notes: what a release's notes may be.
said() { # file: what trek_check_notes said about it (its status in $checked)
  if trek_check_notes "$1" 2> "$WORK/said"; then checked=0; else checked=1; fi
}
said "$FIX/notes-good.md"
ensure "check: New, Improved and Fixed sections of lines pass" [ "$checked" -eq 0 ]
ensure "check: a good file says nothing" [ ! -s "$WORK/said" ]
for f in notes-without-block.md notes-with-block.md notes-with-windows-line.md; do
  said "$FIX/$f"
  ensure "check: $f passes (the install block isn't checked)" [ "$checked" -eq 0 ]
done
said "$FIX/notes-bad.md"
ensure "check: a bad file fails" [ "$checked" -eq 1 ]
says() { # what, text the check must have said
  ensure "check, bad file: $1" grep -qF -- "$2" "$WORK/said"
}
says "a line before any section" "notes-bad.md line 1: a line before any section"
says "CI is internal" 'line 3: "ci" is internal'
says "a price" "line 4: an amount of money"
says "a path names the code" 'line 5: "docs/" names the code'
says "the draft's comment left in" "line 6: a comment left from the draft"
says "an unknown section" 'line 7: "## Changes": the sections are'
says "refactoring is internal" 'line 8: "refactored" is internal'
says "a section twice" 'line 9: "## New" twice'
says "an empty section" '"## Fixed" has no lines'

# Each internal word, alone in an otherwise good file: the check names it.
for line in "Pricing for Trek Plus in every storefront" "Tests wait longer for StoreKit" \
            "Feature map: Lead is bots pick 8" "Scrubber: Windows names no one" \
            "WIP: save point" "Record the gate in the parity ledger" "README shows today's app" \
            "Sentry reports leave out IPs" "Plus costs 30 EUR a year" "Plus is €4 a month"; do
  printf '## Fixed\n- %s\n' "$line" > "$WORK/one.md"
  said "$WORK/one.md"
  ensure "check: \"$line\" is refused" [ "$checked" -eq 1 ]
done
# Words that only look internal pass: a word that contains one, and plain user talk.
for line in "Decisions and specific notices read better" "Latest replies show in Bots" \
            "TestFlight builds open the right thread" "Passkeys keep \"allow for this session\""; do
  printf '## Fixed\n- %s\n' "$line" > "$WORK/one.md"
  said "$WORK/one.md"
  ensure "check: \"$line\" passes" [ "$checked" -eq 0 ]
done
# A draft's comment counts once, however many lines it has.
printf '## Fixed\n- A crash.\n<!-- Settle these:\n  #6 Tidy the schedule test\n  #7 Another\n-->\n' > "$WORK/comment.md"
said "$WORK/comment.md"
ensure "check: a long comment fails" [ "$checked" -eq 1 ]
ensure "check: a long comment is one problem" [ "$(wc -l < "$WORK/said")" -eq 1 ]
printf '' > "$WORK/empty.md"
said "$WORK/empty.md"
ensure "check: an empty file fails" grep -q 'no notes' "$WORK/said"

# trek_require_notes: stable and beta need a file; a nightly may go without.
req() { trek_require_notes "$@" 2> "$WORK/said"; }
ensure "require: a beta without notes is refused" sh -c ". '$ROOT/script/lib/notes.sh'; ! trek_require_notes '' beta 2>/dev/null"
ensure "require: a stable release without notes is refused" sh -c ". '$ROOT/script/lib/notes.sh'; ! trek_require_notes '' stable 2>/dev/null"
req "" beta || true
ensure "require: the refusal says how to write them" grep -q 'agent-cli release notes' "$WORK/said"
ensure "require: a nightly may go without notes" req "" nightly
ensure "require: a beta with good notes may go" req "$FIX/notes-good.md" beta
ensure "require: a nightly's notes are checked too" sh -c ". '$ROOT/script/lib/notes.sh'; ! trek_require_notes '$FIX/notes-bad.md' nightly 2>/dev/null"

if [ "$fails" -ne 0 ]; then
  echo "$fails failed"
  exit 1
fi
echo "all passed"
