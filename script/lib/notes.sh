# Release notes for script/release.sh (POSIX sh: sourced by the zsh script, by release.yml's
# notes check, by bin/agent-cli's, and by script/tests/release-notes.sh).
#
# The notes are what Trek shows under "What's new" and the top of the GitHub release: written for
# the people who use Trek, never the commit log. ./bin/agent-cli release notes drafts them from the
# merged pull requests' "Release notes" sections (script/release-notes.py), someone reads the draft
# over, and the release is dispatched with it (docs/RELEASING.md, "Release notes").
#
#   trek_check_notes <notes file>             problems on stderr; fails when there are any
#   trek_require_notes <notes file or ""> <channel>
#                                             trek_check_notes, and stable and beta need a file
#   trek_write_notes <notes file or ""> <version> <channel> <out dir>
#
# trek_write_notes writes three files into <out dir>:
#   notes.md          the notes file as it is; without one, nightly's line (a nightly needs none),
#                     or for a dry run's beta or stable, a line saying none were given (a real one
#                     stops before this: trek_require_notes). The manifest's "notes" come from this
#                     file, and Trek shows them under "What's new" to someone who has already
#                     installed.
#   release-notes.md  notes.md, a blank line and the install block: the GitHub release's body. It is
#                     written whole on every publish (a beta's moving release included), so the block
#                     is never there twice. Every release carries it, so whoever writes the notes
#                     doesn't have to remember the Windows folder rule. A notes file that already has
#                     an install block keeps its own.
#   commits.md        the commit subjects since the channel's last tag, for the run's log only: it
#                     is never published (internal work has no place in users' notes).

# What a nightly says without notes of its own. Windows' half says the same (script/release.ps1).
TREK_NIGHTLY_NOTE="- The newest changes to Trek, built nightly before they reach Beta."
TREK_NO_NOTES="- No release notes were given."

# What marks a line as internal: the build, tests and docs, how the code is laid out, work in
# progress, and the business (prices, plans, storefronts). TREK_NOTES_INTERNAL is whole words or
# phrases (matched in lower case, between non-letters); TREK_NOTES_PATHS is parts of paths and file
# names, anywhere. A line for users can always be said without them.
TREK_NOTES_INTERNAL='ci|tests?|testing|clippy|lints?|linter|refactor|refactors|refactored|refactoring|wip|save[- ]?points?|feature map|ledger|parity|scrubber|readme|changelog|workflows?|github actions|sentry|posthog|prices?|priced|pricing|storefronts?|revenue|conversion|trial eligibility|entitlements?|app store connect (setup|listing|review)|review notes|usd|eur|gbp'
TREK_NOTES_PATHS='docs/|crates/|script/|[.](ya?ml|rs|sh|py|toml|md)([^a-z]|$)'

# Problems with a notes file, on stderr; fails when there are any. Up to its install block (when it
# has one), a notes file is "## New", "## Improved" and "## Fixed" sections, each at most once and
# none empty, of "- " lines (a line indented two spaces goes on with the one above), with no
# comment left from the draft, nothing internal and no amounts of money. Before them it may have
# "## In short": up to five lines of at most 80 characters, which the update card shows by themselves
# (`changelog::in_short` in trek-core reads them).
trek_check_notes() { # notes file
  [ -f "$1" ] || { echo "no notes file at $1" >&2; return 1; }
  # Patterns go in through the environment: awk -v would read their backslashes as escapes.
  TREK_NOTES_INTERNAL=$TREK_NOTES_INTERNAL TREK_NOTES_PATHS=$TREK_NOTES_PATHS awk '
    function bad(why) { printf "%s line %d: %s\n", FILENAME, FNR, why > "/dev/stderr"; problems++ }
    function shut() {
      if (section != "" && bullets[section] == 0) {
        printf "%s: \"%s\" has no lines\n", FILENAME, section > "/dev/stderr"; problems++
      }
    }
    BEGIN { internal = ENVIRON["TREK_NOTES_INTERNAL"]; paths = ENVIRON["TREK_NOTES_PATHS"] }
    /^## Install/ || /^\*\*Windows\*\*:/ { exit }
    # A comment (the draft marks what is left to settle with them) counts once, however long.
    incomment { if (/-->/) incomment = 0; next }
    /<!--/ { bad("a comment left from the draft: settle what it says, then delete it"); incomment = !/-->/; next }
    /-->/ { bad("a comment left from the draft: settle what it says, then delete it"); next }
    /^[[:space:]]*$/ { next }
    /^## / {
      shut()
      section = $0
      sub(/[[:space:]]+$/, "", section)
      if (section == "## In short") {
        if (sections > 0) bad("\"## In short\" comes first, and once")
      } else if (section != "## New" && section != "## Improved" && section != "## Fixed") {
        bad("\"" section "\": the sections are \"## New\", \"## Improved\" and \"## Fixed\"")
      } else if (section in seen) {
        bad("\"" section "\" twice: one of each")
      }
      seen[section] = 1
      sections++
      next
    }
    /^- / || /^  [^ ]/ {
      if (section == "") { bad("a line before any section: put it under \"## New\", \"## Improved\" or \"## Fixed\""); next }
      if ($0 ~ /^-[[:space:]]*$/) { bad("an empty line of notes"); next }
      if (section == "## In short") {
        if ($0 !~ /^- /) bad("a line of \"## In short\" is one line")
        else if (length($0) > 82) bad("a line of \"## In short\" is at most 80 characters")
        if ($0 ~ /^- / && ++bullets[section] == 6) bad("\"## In short\" is at most five lines")
      } else if ($0 ~ /^- /) { bullets[section]++; total++ }
      line = " " tolower($0) " "
      if (match(line, "[^a-z](" internal ")[^a-z]")) {
        bad("\"" substr(line, RSTART + 1, RLENGTH - 2) "\" is internal: say what someone using Trek sees or gets, or leave the line out")
      } else if (match(line, paths)) {
        bad("\"" substr(line, RSTART, RLENGTH) "\" names the code: say what someone using Trek sees or gets")
      }
      if (line ~ /(\$|€|£|¥) ?[0-9]|[0-9] ?(\$|€|£|¥)/) {
        bad("an amount of money: prices stay out of the notes")
      }
      next
    }
    /^- *$/ { bad("an empty line of notes"); next }
    { bad("only \"## New\", \"## Improved\" and \"## Fixed\" headings and \"- \" lines (two spaces go on with the line above)") }
    END {
      shut()
      if (total == 0) { printf "%s: no notes\n", FILENAME > "/dev/stderr"; problems++ }
      exit (problems > 0)
    }
  ' "$1"
}

# Whether a release may go out with these notes: stable and beta need a notes file, and any notes
# file must pass trek_check_notes. A nightly without one gets $TREK_NIGHTLY_NOTE.
trek_require_notes() { # notes file or "", channel
  if [ -z "$1" ]; then
    [ "$2" = nightly ] && return 0
    echo "a $2 release needs release notes: ./bin/agent-cli release notes drafts them from the merged pull requests; read them over, then dispatch with -F notes=@<file> (docs/RELEASING.md, \"Release notes\")" >&2
    return 1
  fi
  trek_check_notes "$1"
}

# The commit subjects since the channel's last tag, one "- " line each: for the run's log, never
# for users.
trek_commit_subjects() { # channel
  # The most recent tag of the channel's line, by when it was made: git's version sort would put
  # 0.3.0-beta.1 after 0.3.0. Stable skips prereleases; nightly starts from its own tag.
  case $1 in
    stable) commits_since=$(git tag --list 'v[0-9]*' --sort=-creatordate | grep -v -- - | head -1 || true) ;;
    nightly)
      if git rev-parse -q --verify refs/tags/nightly >/dev/null; then commits_since=nightly
      else commits_since=$(git tag --list 'v[0-9]*' --sort=-creatordate | head -1 || true); fi ;;
    *) commits_since=$(git tag --list 'v[0-9]*' --sort=-creatordate | head -1 || true) ;;
  esac
  commits_range=HEAD
  [ -z "$commits_since" ] || commits_range="$commits_since..HEAD"
  git log --no-merges --invert-grep --grep='^Release v' --format='- %s' "$commits_range"
}

# The install block, one bullet per platform. Its wording lives only here: README.md's Install
# sections say the same things, so change them together (docs/RELEASING.md). The Mac's points to
# the disk image first; the archive is the same app, the one the updater downloads. With
# TREK_NOTARIZED=1 (release.sh, when Apple notarized the release) it drops the Open Anyway step.
trek_install_block() {
  echo "## Install"
  echo
  # The quoted heredocs keep the backticks and the backslashes of the Windows paths as they are.
  if [ "${TREK_NOTARIZED:-0}" = 1 ]; then
    cat <<'EOF' | sed "s/@VERSION@/$1/g"
- **macOS** (13 or later): download `Trek-@VERSION@-darwin-aarch64.dmg` for Apple silicon or `Trek-@VERSION@-darwin-x86_64.dmg` for an Intel Mac, open it and drag **Trek** onto **Applications**. (`Trek-@VERSION@-darwin-aarch64.app.tar.gz` and `Trek-@VERSION@-darwin-x86_64.app.tar.gz` are the same apps as archives: unpack yours and move **Trek.app** to Applications.)
EOF
  else
    cat <<'EOF' | sed "s/@VERSION@/$1/g"
- **macOS** (13 or later): download `Trek-@VERSION@-darwin-aarch64.dmg` for Apple silicon or `Trek-@VERSION@-darwin-x86_64.dmg` for an Intel Mac, open it and drag **Trek** onto **Applications**. Apple hasn't notarized Trek, so macOS won't open it the first time: click **Done**, then in **System Settings › Privacy & Security** scroll to **Security**, click **Open Anyway** beside "Trek was blocked" and **Open Anyway** again. It asks only once. (`Trek-@VERSION@-darwin-aarch64.app.tar.gz` and `Trek-@VERSION@-darwin-x86_64.app.tar.gz` are the same apps as archives: unpack yours and move **Trek.app** to Applications.)
EOF
  fi
  cat <<'EOF' | sed "s/@VERSION@/$1/g"
- **Windows**: run `Trek-Setup-x86_64.exe`. It installs for you alone and asks for no administrator. SmartScreen warns once: **More info**, then **Run anyway**. Updates install in place from Settings → Updates. (`Trek-@VERSION@-windows-x86_64.zip` is the same app without an installer: unzip it into a folder of its own that Windows doesn't guard, such as `C:\Users\<you>\Trek` or `%LOCALAPPDATA%\Programs\Trek`, not Documents, Desktop, Downloads or Program Files, and run `trek.exe`.)
EOF
  # Linux's bullet isn't here: script/release-linux.sh adds it (trek_add_linux_line) once its
  # downloads are on the release, so a release whose Linux build failed doesn't offer them.
}

# Linux's bullet of the install block. A preview for now: the README's Linux steps say so too.
trek_linux_install_line() { # version
  # The .deb is named with the release version too (script/bundle-linux.sh: GitHub renames a ~).
  cat <<'EOF' | sed "s/@VERSION@/$1/g"
- **Linux** (a preview; Ubuntu 22.04, Debian 12, Fedora 36 or later; x86_64 or Arm): on Ubuntu or Debian, `sudo apt install ./trek_@VERSION@_amd64.deb` (`_arm64.deb` on Arm) installs Trek with what it needs, and Trek says in Settings → Updates when a new version is out, whose `.deb` you install to update. Elsewhere, download `Trek-@VERSION@-linux-x86_64.AppImage` (`-linux-aarch64` on Arm), make it executable and run it: it updates itself from Settings → Updates, and needs GTK 3 and WebKitGTK 4.1 from your package manager. (`Trek-@VERSION@-linux-x86_64.tar.gz` is the same app as a folder.)
EOF
}

# A release body (the file) with Linux's bullet, on stdout: after the Windows bullet, else at the
# end. A body that has one already is left as it is, so publishing again adds no second.
trek_add_linux_line() { # body file, version
  if grep -q '^- \*\*Linux\*\*' "$1"; then
    cat "$1"
    return
  fi
  linux_line=$(trek_linux_install_line "$2")
  if grep -q '^- \*\*Windows\*\*' "$1"; then
    awk -v line="$linux_line" '{ print } /^- \*\*Windows\*\*/ && !done { print line; done = 1 }' "$1"
  else
    cat "$1"
    [ -z "$(tail -c 1 "$1")" ] || echo
    echo
    echo "$linux_line"
  fi
}

trek_write_notes() {
  notes_file=$1
  notes_version=$2
  notes_channel=$3
  notes_out=$4
  if [ -n "$notes_file" ]; then
    cp "$notes_file" "$notes_out/notes.md"
  elif [ "$notes_channel" = nightly ]; then
    echo "$TREK_NIGHTLY_NOTE" > "$notes_out/notes.md"
  else
    echo "$TREK_NO_NOTES" > "$notes_out/notes.md"
  fi
  # Outside a git checkout (or with no commits) there is simply no record.
  trek_commit_subjects "$notes_channel" > "$notes_out/commits.md" 2>/dev/null || : > "$notes_out/commits.md"

  if grep -q -E '^(## Install|\*\*Windows\*\*:)' "$notes_out/notes.md"; then
    cp "$notes_out/notes.md" "$notes_out/release-notes.md"
    echo "• release-notes.md: the notes file's own install block kept, none added"
  else
    {
      cat "$notes_out/notes.md"
      # A last line without its newline gets one, so the blank line below is a real blank line.
      [ -z "$(tail -c 1 "$notes_out/notes.md")" ] || echo
      echo
      trek_install_block "$notes_version"
    } > "$notes_out/release-notes.md"
    echo "• release-notes.md: the notes and the install block"
  fi
}
