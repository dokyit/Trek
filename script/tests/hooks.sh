#!/usr/bin/env bash
# Tests for what keeps agents out of each other's way on a shared machine: the build lock
# (script/cargo-locked), the pre-push hook's quick checks, its use of the lock when asked for in
# full and its early return for a push that only deletes, Claude Code's Stop hook (script/hooks/claude-stop.py), and the check's reading of every
# failed test file (trek-dev). A stand-in cargo answers, so nothing compiles and it takes seconds,
# on the Mac's bash 3.2, on Linux, and in Git Bash on Windows (whose lock is script/lib/cargo-lock.ps1's):
#
#   bash script/tests/hooks.sh
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fails=0
same() { # what, actual, expected
  if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: got '$2', wanted '$3'"; fails=$((fails + 1)); fi
}
has() { # what, text, the part it must hold
  case "$2" in *"$3"*) echo "ok    $1" ;; *) echo "FAIL  $1: no '$3' in '$2'"; fails=$((fails + 1)) ;; esac
}

# A cargo that says what it was asked and with which settings, and can fail, or stay until a file
# appears (a build that has the lock for as long as the test wants).
mkdir -p "$WORK/bin"
cat > "$WORK/bin/cargo" <<'EOF'
#!/bin/sh
echo "cargo $*" >> "$CALLS"
echo "cargo $* jobs=${CARGO_BUILD_JOBS:-unset} incremental=${CARGO_INCREMENTAL:-unset}"
[ -z "${FAKE_CARGO_SAYS:-}" ] || echo "debug=${CARGO_PROFILE_DEV_DEBUG:-unset} target=${CARGO_TARGET_DIR:-unset}"
if [ -n "${FAKE_CARGO_UNTIL:-}" ]; then
  while [ ! -e "$FAKE_CARGO_UNTIL" ]; do sleep 0.2; done
fi
exit "${FAKE_CARGO_EXIT:-0}"
EOF
chmod +x "$WORK/bin/cargo"
export CALLS="$WORK/calls" TREK_CARGO_LOCK="$WORK/build.lock"
export PATH="$WORK/bin:$PATH"
unset TREK_CARGO_LOCK_HOLDER
unset CI CARGO_BUILD_JOBS CARGO_INCREMENTAL CARGO_PROFILE_DEV_DEBUG TREK_CARGO_LOCK_WAIT CARGO_TARGET_DIR TREK_PRE_PUSH_FULL
export TREK_CARGO_MIN_FREE_GB=0   # however full this disk is; the refusal's own tests say otherwise
export TREK_SHARED_TARGET="$WORK/shared-target"   # never this Mac's own
locked="$ROOT/script/cargo-locked"
# A checkout of its own to stand in: own-sources.py notes, and touches, the files of the one it is in.
mkdir -p "$WORK/plain" && git -C "$WORK/plain" init -q
windows=no
[ "${OS:-}" != Windows_NT ] || windows=yes
if [ "$windows" = yes ] || command -v lockf >/dev/null 2>&1 || command -v flock >/dev/null 2>&1; then locks=yes; else locks=no; fi
echo "      (a lock to take here: $locks)"
native() { if [ "$windows" = yes ]; then cygpath -m "$1"; else echo "$1"; fi; } # a path as cargo gets it
building() { # a build named $1 takes the lock and keeps it until `built`
  rm -f "$WORK/built"
  FAKE_CARGO_UNTIL="$WORK/built" "$locked" build -p "$1" >/dev/null &
  build=$!
  tries=0
  until grep -q -- "-p $1" "$CALLS" 2>/dev/null || [ "$tries" -ge 100 ]; do sleep 0.2; tries=$((tries + 1)); done
}
built() { : > "$WORK/built"; wait "$build"; }

# --- script/cargo-locked
cd "$WORK/plain"
if [ "$locks" = yes ]; then
  same "cargo gets its arguments and the shared machine's settings" "$("$locked" check -p trek-words)" "cargo check -p trek-words jobs=6 incremental=0"
  same "settings already made are kept" "$(CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=1 "$locked" build)" "cargo build jobs=2 incremental=1"
  same "in CI the jobs are the runner's own" "$(CI=true "$locked" build)" "cargo build jobs=unset incremental=0"
  says() { FAKE_CARGO_SAYS=1 "$locked" "$@" | tail -1; }
  if [ "$(uname -s)" = Darwin ]; then into="$TREK_SHARED_TARGET"; else into=unset; fi
  same "tests go without debug info, into the folder checkouts share on a Mac" "$(says test -p trek-words)" "debug=0 target=$into"
  same "so do check and clippy, a toolchain named first too" "$(says check; says +nightly clippy)" "debug=0 target=$into
debug=0 target=$into"
  same "and a flag's own value isn't taken for the command" "$(says --config a.toml --color never test; says --config=a.toml -Z x check)" "debug=0 target=$into
debug=0 target=$into"
  same "a build keeps its line tables" "$(says build)" "debug=unset target=$into"
  same "a folder and a level already named are kept" "$(CARGO_TARGET_DIR="$WORK/mine" CARGO_PROFILE_DEV_DEBUG=1 says test)" "debug=1 target=$(native "$WORK/mine")"
  same "and CI's builds are as they were" "$(CI=true says test)" "debug=unset target=unset"
  same "a release build keeps its symbols in target" "$(TREK_RELEASE_BUILD=1 "$ROOT/script/lib/target-dir.sh")" target
  has "a full disk is refused, and says how to make room" "$(TREK_CARGO_MIN_FREE_GB=1000000 "$locked" build 2>&1)" "trim first (./bin/agent-cli disk)"
  same "with no build" "$(TREK_CARGO_MIN_FREE_GB=1000000 "$locked" build >/dev/null 2>&1; echo $?)" 1
  same "but not in CI, whose runners are small" "$(CI=true TREK_CARGO_MIN_FREE_GB=1000000 "$locked" build >/dev/null 2>&1; echo $?)" 0
  same "nor when the refusal is turned off" "$(TREK_CARGO_MIN_FREE_GB=0 "$locked" build >/dev/null 2>&1; echo $?)" 0
else
  same "with no lock to take, cargo runs as it is" "$("$locked" check -p trek-words)" "cargo check -p trek-words jobs=unset incremental=unset"
fi
same "cargo's exit is the script's" "$(FAKE_CARGO_EXIT=101 "$locked" test >/dev/null 2>&1; echo $?)" 101
same "no arguments is a usage error" "$("$locked" >/dev/null 2>&1; echo $?)" 64

if [ "$locks" = yes ]; then
  # Two at once: the first has the lock, the second gives up after its wait and says so.
  : > "$CALLS"
  building first
  second=$(TREK_CARGO_LOCK_WAIT=1 "$locked" build -p second 2>&1)
  same "a second build gives up after its wait, with 75" "$?" 75
  same "naming the build that has the lock" "${second##*: }" "cargo build -p first); run this again"
  TREK_CARGO_LOCK_WAIT=30 "$locked" build -p third >/dev/null 2>&1 &
  third=$!
  sleep 1
  same "a third waits for it" "$(tr '\n' ',' < "$CALLS")" "cargo build -p first,"
  built
  wait "$third"
  same "and runs once the first is done" "$?" 0
  same "one at a time, and the second never started cargo" "$(tr '\n' ',' < "$CALLS")" "cargo build -p first,cargo build -p third,"

  # A command that already holds the lock (the old habit, `lockf -k <lock> <command>`, or this
  # script's own cargo starting it again) must not wait for itself.
  if [ "$windows" = yes ]; then
    # Through a script, as the lock's own command line is a Windows one.
    outer() {
      powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$ROOT/script/lib/cargo-lock.ps1")" \
        "$(cygpath -w "$(command -v sh)")" -c 'exec "$@"' sh "$@"
    }
  elif command -v lockf >/dev/null 2>&1; then
    outer() { lockf -k "$TREK_CARGO_LOCK" "$@"; }
  else
    outer() { flock "$TREK_CARGO_LOCK" "$@"; }
  fi
  same "under the lock already: cargo at once" "$(TREK_CARGO_LOCK_WAIT=1 outer "$locked" build -p inside 2>&1)" "cargo build -p inside jobs=6 incremental=0"
  printf '#!/bin/sh\nsh -c '"'"'"$0" build -p deep'"'"' "$1"\n' > "$WORK/bin/deeper"
  chmod +x "$WORK/bin/deeper"
  same "and two shells further down" "$(TREK_CARGO_LOCK_WAIT=1 outer deeper "$locked" 2>&1)" "cargo build -p deep jobs=6 incremental=0"
  same "a shell that only names the lock holds nothing" "$(building other; TREK_CARGO_LOCK_WAIT=1 sh -c ": lockf $TREK_CARGO_LOCK ; \"\$0\" build -p outside" "$locked" >/dev/null 2>&1; echo $?; built)" 75
fi

if [ "$windows" = yes ]; then
  # The arguments reach cargo as they were given, past a Windows command line.
  same "arguments with quotes, spaces and a trailing backslash" \
    "$("$locked" build --config 'a="b c"' "it's" 'C:\x y\' '*' -- -D warnings)" \
    "cargo build --config a=\"b c\" it's C:\\x y\\ * -- -D warnings jobs=6 incremental=0"

  # The holder killed: its build ends with it, and the next has the lock at once.
  : > "$CALLS"
  building doomed
  pid=$(sed 's/:.*//' "$WORK/build.lock")
  MSYS2_ARG_CONV_EXCL='*' taskkill.exe /F /PID "$pid" >/dev/null 2>&1
  same "the holder is a process that can be killed" "$?" 0
  same "and then the lock is free" "$(TREK_CARGO_LOCK_WAIT=2 "$locked" build -p next 2>&1)" "cargo build -p next jobs=6 incremental=0"
  wait "$build"
  stand_ins() { ps -ef | grep -c "[b]in/cargo build -p doomed"; }
  same "and the build it had started is gone" "$(stand_ins)" 0
  # From PowerShell, as trek-dev.ps1 and script/capture.ps1 start cargo: the same lock.
  building bash
  ps1=$(cygpath -w "$ROOT/script/lib/cargo-lock.ps1")
  said=$(TREK_CARGO_LOCK_WAIT=1 powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$ps1" cmd.exe /c exit 3 2>&1)
  same "a PowerShell script waits for the same lock" "$?" 75
  has "and says who has it" "$said" "cargo build -p bash); run this again"
  built
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$ps1" cmd.exe //c exit 3
  same "and its command's exit is its own" "$?" 3
fi

# --- script/lib/own-sources.py: checkouts that share a target folder. The stand-in cargo does what
# matters of the real one: it builds a crate again only when a source is newer than what it built.
if [ "$locks" = yes ] && [ "$windows" = no ] && command -v python3 >/dev/null 2>&1; then
  mkdir -p "$WORK/fresh" "$WORK/shared"
  cat > "$WORK/fresh/cargo" <<'EOF'
#!/bin/sh
for crate in $*; do
  out="$CARGO_TARGET_DIR/$crate"
  if [ ! -f "$out" ] || [ -n "$(find "crates/$crate" -type f -newer "$out")" ]; then
    : > "$out.new"
    mkdir -p "$CARGO_TARGET_DIR/debug/.fingerprint/$crate"
    : > "$CARGO_TARGET_DIR/debug/.fingerprint/$crate/invoked.timestamp"
    cat "crates/$crate/lib.rs" > "$out.text"
    if [ -n "${EDIT:-}" ]; then sleep 1; echo "$EDIT" > "crates/$crate/lib.rs"; fi
    mv "$out.new" "$out"
    echo "$crate" >> "$CARGO_TARGET_DIR/built"
  fi
  printf '%s=%s ' "$crate" "$(cat "$out.text")"
done
EOF
  chmod +x "$WORK/fresh/cargo"
  checkout() { # name, what crate one holds, what crate two holds
    mkdir -p "$WORK/$1/crates/one" "$WORK/$1/crates/two" "$WORK/$1/script/lib"
    cp "$locked" "$WORK/$1/script/"
    cp "$ROOT/script/lib/own-sources.py" "$WORK/$1/script/lib/"
    echo "$2" > "$WORK/$1/crates/one/lib.rs"
    echo "$3" > "$WORK/$1/crates/two/lib.rs"
    touch -t 202601010000 "$WORK/$1/crates/one/lib.rs" "$WORK/$1/crates/two/lib.rs"
    git -C "$WORK/$1" init -q
    git -C "$WORK/$1" add -A
  }
  in_shared() { (cd "$WORK/$1" && shift && PATH="$WORK/fresh:$PATH" CARGO_TARGET_DIR="$WORK/shared" script/cargo-locked "$@" 2>&1); }
  checkout a a1 same
  checkout b b1 same
  checkout c a1 c2
  same "a first build is this checkout's" "$(in_shared a one two)" "one=a1 two=same "
  same "the next checkout's isn't the first one's" "$(in_shared b one two)" "one=b1 two=same "
  same "and what both have alike is built once" "$(tr '\n' ' ' < "$WORK/shared/built")" "one two one "
  same "back in the first, its own again" "$(in_shared a one)" "one=a1 "
  same "a third, whose other crate differs" "$(in_shared c two)" "two=c2 "
  same "a crate only that one built since isn't taken for the first's" "$(in_shared a two)" "two=same "
  same "nor the first's for the third's" "$(in_shared c one two)" "one=a1 two=c2 "
  echo a2 > "$WORK/a/crates/one/lib.rs"
  same "an edit not yet committed counts" "$(in_shared a one)" "one=a2 "
  same "and stays out of the others" "$(in_shared c one)" "one=a1 "
  echo a3 > "$WORK/a/crates/one/lib.rs"
  EDIT=a4 in_shared a one >/dev/null
  same "an edit made while it built stays out of the others too" "$(in_shared c one)" "one=a1 "
  same "and is built next in its own" "$(in_shared a one)" "one=a4 "
  (cd "$WORK/b" && CARGO_TARGET_DIR="$WORK/shared" "$WORK/fresh/cargo" two >/dev/null; echo b2 > crates/two/lib.rs; CARGO_TARGET_DIR="$WORK/shared" "$WORK/fresh/cargo" two >/dev/null)
  same "nor is what cargo built by itself taken for this one's" "$(in_shared a two)" "two=same "
  cp "$ROOT/script/lib/keep-built.sh" "$WORK/a/script/lib/"
  # In subshells: sh keeps what is set before a function for what comes after it.
  (export TREK_BUILT_TO="$WORK/kept" TREK_BUILT=one.text; in_shared a one >/dev/null)
  (in_shared b one >/dev/null)
  same "what a build is asked to keep stays its own when the next replaces it" "$(cat "$WORK/kept/one.text" "$WORK/shared/one.text" | tr '\n' ' ')" "a4 b1 "
  (export TREK_BUILT_TO="$WORK/none" TREK_BUILT=missing; in_shared a one >/dev/null 2>&1)
  same "and one that isn't there is a failure" "$?" 1
  same "as a failed build is, which keeps nothing" "$(TREK_BUILT_TO="$WORK/none" TREK_BUILT=one.text FAKE_CARGO_EXIT=101 "$locked" build >/dev/null 2>&1; echo $?; ls "$WORK/none")" 101
  same "cargo's exit is still the script's" "$(CARGO_TARGET_DIR="$WORK/shared" FAKE_CARGO_EXIT=101 "$locked" test >/dev/null 2>&1; echo $?)" 101
fi

# --- script/hooks/pre-push. Its site check is python3's: a stand-in says yes, the hook's order is
# what is under test.
mkdir -p "$WORK/hookbin"
cat > "$WORK/hookbin/python3" <<'EOF'
#!/bin/sh
case "$1" in */own-sources.py) shift; exec "$@" ;; esac   # what cargo-locked starts cargo through
echo "python3 $*" >> "$CALLS"
EOF
chmod +x "$WORK/hookbin/python3"
hook() { (PATH="$WORK/hookbin:$PATH" TREK_CARGO_LOCK_WAIT=1 "$ROOT/script/hooks/pre-push" origin https://example.invalid/trek.git); }
zeros=0000000000000000000000000000000000000000
sha=1111111111111111111111111111111111111111

: > "$CALLS"
out=$(printf '(delete) %s refs/heads/gone %s\n' "$zeros" "$sha" | hook 2>&1; echo "exit $?")
same "a push that deletes a branch returns at once" "$out" "exit 0"
out=$(printf '(delete) %s refs/heads/a %s\n(delete) %s%s refs/tags/b %s\n' "$zeros" "$sha" "$zeros" "$zeros" "$sha" | hook 2>&1; echo "exit $?")
same "and one that deletes two, a longer hash among them" "$out" "exit 0"
same "with nothing run" "$(wc -l < "$CALLS" | tr -d ' ')" 0

: > "$CALLS"
printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | hook >/dev/null 2>&1
same "a push of commits runs the checks" "$?" 0
wanted="cargo fmt --all -- --check,python3 script/site/stamp.py site --check,"
same "rustfmt and the site's stamps, which compile nothing" "$(tr '\n' ',' < "$CALLS")" "$wanted"
: > "$CALLS"
printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | TREK_PRE_PUSH_FULL=1 hook >/dev/null 2>&1
same "asked for in full, it runs what compiles too" "$?" 0
bugs="-- -A clippy::all -D clippy::correctness -D clippy::suspicious"
full="${wanted}cargo test -q -p trek-words,cargo test -q -p trek-app --lib -- prompt_budget,cargo test -q -p trek-mcp --bin trek-mcp -- prompt_budget,cargo clippy -q -p trek-app --all-targets --locked $bugs,cargo clippy -q --workspace --lib --bins --locked $bugs,cargo check -q --workspace --all-targets --locked,"
same "the word table, the prompt budgets, the bug lints and warnings as errors" "$(tr '\n' ',' < "$CALLS")" "$full"
: > "$CALLS"
printf '(delete) %s refs/heads/gone %s\nrefs/heads/new %s refs/heads/new %s\n' "$zeros" "$sha" "$sha" "$zeros" | hook >/dev/null 2>&1
same "a deletion beside commits runs them too" "$(tr '\n' ',' < "$CALLS")" "$wanted"
: > "$CALLS"
hook < /dev/null >/dev/null 2>&1
same "and so does a run with no refs to read" "$(tr '\n' ',' < "$CALLS")" "$wanted"
same "a failed check refuses the push" "$(printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | FAKE_CARGO_EXIT=1 hook >/dev/null 2>&1; echo $?)" 1

if [ "$locks" = yes ]; then
  : > "$CALLS"
  building elsewhere
  printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | hook >/dev/null 2>&1
  same "another build in the way: the push goes through, having nothing to build" "$?" 0
  out=$(printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | TREK_PRE_PUSH_FULL=1 hook 2>&1)
  same "in full, it stops with 75" "$?" 75
  built
  has "and says to go again" "$out" "cargo build -p elsewhere); run this again"
  same "after rustfmt and the site's stamps, which need no lock" "$(tr '\n' ',' < "$CALLS")" "cargo build -p elsewhere,$wanted$wanted"
fi

# core.hooksPath can point every worktree at one checkout's hooks: a branch from before the lock
# script has none of its own, and still pushes, under the lock of the script beside the hook.
git init -q "$WORK/old"
cd "$WORK/old"
: > "$CALLS"
printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | hook >/dev/null 2>&1
same "a push from a branch with no lock script of its own goes through" "$?" 0
same "with the same checks" "$(tr '\n' ',' < "$CALLS")" "$wanted"
if [ "$locks" = yes ]; then
  : > "$CALLS"
  building ahead
  printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | TREK_PRE_PUSH_FULL=1 hook >/dev/null 2>&1
  same "and in full waits its turn like any other" "$?" 75
  built
fi
cd "$ROOT"

# --- script/hooks/claude-stop.py
if command -v python3 >/dev/null 2>&1; then python=python3; else python=python; fi
stop() { # the hook's exit for this input, its words on stderr kept in $WORK/said
  printf '%s' "$1" | "$python" -I "$ROOT/script/hooks/claude-stop.py" 2> "$WORK/said" >/dev/null
  echo $?
}
ends() { # what, wanted exit, the turn's last message (JSON string contents)
  input='{"session_id":"s","hook_event_name":"Stop","stop_hook_active":false,"last_assistant_message":"'$3'"}'
  same "$1" "$(stop "$input")" "$2"
}
export TREK_STOP_HOOK_NAMES= # no names but the ones a case gives: not whatever git calls whoever runs this
ends "queued behind another build is sent back" 2 "Tests are queued behind the load check; I will pick up when they report."
has "with how to wait" "$(cat "$WORK/said")" 'Wait in the foreground, in this same turn, in steps of about a minute: `timeout 80 gh pr checks <n> --watch --interval 20`'
ends "waiting for the check is sent back" 2 "Waiting for the check to finish."
ends "a watcher that will notify is sent back" 2 "Stopped my duplicate watcher. One remains, and it will notify me when the tests finish."
ends "a recap that still waits for CI is sent back, however long the report under it" 2 "---\\n**Done** Opened PR #12.\\n**Still to do** Waiting for CI to finish, then merge.\\n\\n$(printf 'detail %.0s' $(seq 1 400))"
ends "a merge still to come is no merge" 2 "Waiting for the checks. Once #12 is merged I will delete the branch."
ends "nor is one that can happen" 2 "Waiting for the checks; once they pass it can be merged into main."
ends "a finished merge ends the turn" 0 "---\\n**Done:** PR #300 is green and merged.\\n**Still to do:** Nothing"
ends "and one with a build still running elsewhere" 0 "PR #300 is merged into main. The nightly is still waiting for a build runner, which is not this thread's to sit out."
ends "a question for the person ends the turn" 0 "The beta is built. Waiting for your go before the stable release run."
ends "so does one left to the maintainer" 0 "The fix is pushed. Still waiting for the checks, which only the maintainer can rerun."
named="Robin decides on the release; still waiting for the checks."
ends "a name the hook was never given is nobody's" 2 "$named"
TREK_STOP_HOOK_NAMES="Sam, Robin"
ends "a name it was given ends the turn" 0 "$named"
TREK_STOP_HOOK_NAMES="Will"
ends "a name is no everyday word" 2 "One watcher remains, and it will notify me when the tests finish."
ends "but is the name as written" 0 "Will decides on the release; still waiting for the checks."
unset TREK_STOP_HOOK_NAMES
git init -q "$WORK/person" && git -C "$WORK/person" config user.name "Robin Vale"
person=$("$python" -I -c 'import json, sys; print(json.dumps(sys.argv[1]))' "$WORK/person")
same "and so does the first name git has for the person" "$(stop '{"cwd":'"$person"',"last_assistant_message":"'"$named"'"}')" 0
same "but not another's" "$(stop '{"cwd":'"$person"',"last_assistant_message":"Vale Street decides; still waiting for the checks."}')" 2
export TREK_STOP_HOOK_NAMES=
ends "so does a named blocker" 0 "Blocked on the macOS runners: none has picked the job up in 40 minutes. Still waiting for the checks."
ends "and a report with no wait in it" 0 "I started the thread; I will report when it is done."
same "a stop already sent back once is let go" "$(stop '{"last_assistant_message":"Waiting for the check to finish.","stop_hook_active":true}')" 0
same "a broken input never holds a session" "$(stop 'not json')" 0
same "nor does one with no message" "$(stop '{"hook_event_name":"Stop"}')" 0
printf '%s\n' '{"type":"user","message":{"content":"go"}}' \
  '{"type":"assistant","message":{"content":[{"type":"text","text":"Waiting for the build to finish."}]}}' \
  '{"type":"system","subtype":"stop"}' > "$WORK/transcript.jsonl"
transcript=$("$python" -I -c 'import json, sys; print(json.dumps(sys.argv[1]))' "$WORK/transcript.jsonl")
input='{"hook_event_name":"Stop","transcript_path":'$transcript'}'
same "without the field, the transcript's last message is read" "$(stop "$input")" 2

# One wait has one owner: a session whose own helper sits the wait out may stop, when its ending
# says so and its transcript shows that helper still out. `session` writes a transcript from the
# lines named; `stops` is the hook's exit for an ending in that session.
thread=11111111-2222-3333-4444-555555555555
session() {
  : > "$WORK/session.jsonl"
  for line in "$@"; do
    case "$line" in
      start) printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_start","name":"mcp__trek-orchestrate__start_thread","input":{"title":"Fix","prompt":"Fix it and wait for the checks."}}]}}' \
        '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_start","content":[{"type":"text","text":"{\n  \"id\": \"'$thread'\",\n  \"status\": \"working\"\n}"}]}]}}' ;;
      refused) printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_start","name":"mcp__trek-orchestrate__start_thread","input":{"prompt":"Fix it."}}]}}' \
        '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_start","is_error":true,"content":"4 sub-agents are running already (\"id\": \"'$thread'\")"}]}}' ;;
      finished) printf '%s\n' '{"type":"user","message":{"content":"[Trek] Thread \u201cFix\u201d (Opus, thread '$thread') finished:\n\nPR #12 is green.\n\nCall read_thread for its full answer."}}' ;;
      failed) printf '%s\n' '{"type":"user","message":{"content":"[Trek] Thread \u201cFix\u201d (Opus, thread '$thread') failed: the agent stopped."}}' ;;
      finished-meanwhile) printf '%s\n' '{"type":"attachment","attachment":{"type":"queued_command","commandMode":"prompt","prompt":[{"type":"text","text":"[Trek] Thread \u201cFix\u201d (Opus, thread '$thread') finished:\n\nPR #12 is green."}]}}' ;;
      again) printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_again","name":"mcp__trek-orchestrate__send_to_thread","input":{"id":"'$thread'","prompt":"One more fix, then wait for the checks."}}]}}' \
        '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_again","content":"Sent."}]}}' ;;
      again-refused) printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_again","name":"mcp__trek-orchestrate__send_to_thread","input":{"id":"'$thread'","prompt":"One more fix."}}]}}' \
        '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_again","is_error":true,"content":"Its worktree folder is gone."}]}}' ;;
      agent-ended) printf '%s\n' '{"type":"attachment","attachment":{"type":"task_status","taskId":"a1b2c3d4e5","status":"completed"}}' ;;
      agent-done-meanwhile) printf '%s\n' '{"type":"attachment","attachment":{"type":"queued_command","commandMode":"task-notification","prompt":"<task-notification>\n<task-id>a1b2c3d4e5</task-id>\n<status>completed</status>\n</task-notification>"}}' ;;
      agent) printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_agent","name":"Agent","input":{"description":"Fix","prompt":"Fix it and wait for the checks."}}]}}' \
        '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_agent","content":[{"type":"text","text":"Async agent launched successfully.\nagentId: a1b2c3d4e5\nThe agent is working in the background."}]}]}}' ;;
      agent-done) printf '%s\n' '{"type":"user","message":{"content":"<task-notification>\n<task-id>a1b2c3d4e5</task-id>\n<status>completed</status>\n<summary>Agent \"Fix\" finished</summary>\n</task-notification>"}}' ;;
      agent-again) printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_message","name":"SendMessage","input":{"to":"a1b2c3d4e5","message":"One more fix."}}]}}' ;;
      waited) printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_waited","name":"Agent","input":{"description":"Review","prompt":"Review the diff.","run_in_background":false}}]}}' \
        '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_waited","content":[{"type":"text","text":"Nothing found. agentId: f6e7d8c9b0, should a background check follow."}]}]}}' ;;
      theirs) printf '%s\n' '{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"tool_use","id":"toolu_theirs","name":"Agent","input":{"prompt":"Watch the checks."}}]}}' \
        '{"type":"user","isSidechain":true,"message":{"content":[{"type":"tool_result","tool_use_id":"toolu_theirs","content":"Async agent launched successfully.\nagentId: 0f0f0f0f0f\nThe agent is working in the background."}]}}' ;;
      cut) printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_cut","name":"mcp__trek-orchestrate__start_th' ;;
    esac >> "$WORK/session.jsonl"
  done
}
stops() { # what, wanted exit, the turn's last message, in the session last written
  input='{"hook_event_name":"Stop","stop_hook_active":false,"last_assistant_message":"'$3'","transcript_path":'$("$python" -I -c 'import json, sys; print(json.dumps(sys.argv[1]))' "$WORK/session.jsonl")'}'
  same "$1" "$(stop "$input")" "$2"
}
theirs="The worker thread is waiting for the checks on #12. Its finish notice starts my next turn."
session start
stops "a wait the session's own thread sits out ends the turn" 0 "$theirs"
stops "and one in the recap" 0 "---\\n**Done** The thread opened #12.\\n**Still to do** The thread is waiting for CI on #12, then I merge.\\n\\n$(printf 'detail %.0s' $(seq 1 400))"
stops "but not a wait that names no helper" 2 "Waiting for the check to finish."
stops "nor a watcher's, with a thread out on other work" 2 "Stopped my duplicate watcher. One remains, and it will notify me when the tests finish."
stops "nor two waits with a helper on one" 2 "The worker thread is waiting for CI on #12. I am waiting for the local build of #13."
stops "nor the session's own, called this thread" 2 "Waiting for the checks on #13; nothing else in this thread until then."
has "and the way out for a helper's wait is said" "$(cat "$WORK/said")" "If a sub-agent or thread you started is sitting this wait out"
session start finished
stops "a thread that has reported back holds no wait" 2 "$theirs"
session start finished-meanwhile
stops "nor one whose notice came during a turn" 2 "$theirs"
session start failed
stops "nor one that failed" 2 "$theirs"
session start finished again
stops "until it is sent more work" 0 "$theirs"
session start finished again-refused
stops "that it took" 2 "$theirs"
session refused
stops "a thread that never started holds none" 2 "$theirs"
session agent
stops "a background sub-agent's wait ends the turn" 0 "The sub-agent is waiting for CI on #12 and reports when it is green."
session agent agent-done
stops "not once it has reported back" 2 "The sub-agent is waiting for CI on #12 and reports when it is green."
session agent agent-ended
stops "nor once its task has ended" 2 "The sub-agent is waiting for CI on #12 and reports when it is green."
session agent agent-done-meanwhile
stops "nor once its notice came during a turn" 2 "The sub-agent is waiting for CI on #12 and reports when it is green."
session agent agent-done agent-again
stops "but again once it is sent more work" 0 "The sub-agent is waiting for CI on #12 and reports when it is green."
session waited
stops "a sub-agent that was waited for is not out" 2 "The sub-agent is waiting for CI on #12 and reports when it is green."
session theirs
stops "nor is a sub-agent's own helper this session's" 2 "The sub-agent is waiting for CI on #12 and reports when it is green."
session cut start
stops "a cut line in the transcript is passed over" 0 "$theirs"
same "the words with no transcript to show a helper are sent back" "$(stop '{"last_assistant_message":"The worker thread is waiting for the checks on #12.","stop_hook_active":false}')" 2
same "and so with a transcript that can't be read" "$(stop '{"last_assistant_message":"The worker thread is waiting for the checks on #12.","transcript_path":"'"$WORK"'/none.jsonl"}')" 2
"$python" -I -c 'import json, sys; hooks = json.load(open(sys.argv[1]))["hooks"]; assert list(hooks) == ["Stop"] and "script/hooks/claude-stop.py" in hooks["Stop"][0]["hooks"][0]["command"]' "$ROOT/.claude/settings.json" 2>/dev/null
same "the project's settings register this hook and nothing else" "$?" 0
if python3 -I -c '' 2>/dev/null; then
  # The registered command itself, as Claude Code runs it: from the project's folder.
  command=$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["hooks"]["Stop"][0]["hooks"][0]["command"])' "$ROOT/.claude/settings.json")
  registered() { # the command's exit for a turn that ends waiting, in the project at $1
    printf '%s' '{"last_assistant_message":"Waiting for the check to finish."}' | CLAUDE_PROJECT_DIR="$1" sh -c "$command" >/dev/null 2>&1
    echo $?
  }
  same "the registered command sends a wait back" "$(registered "$ROOT")" 2
  same "and lets a checkout without the script stop" "$(registered "$WORK/old")" 0
fi

# --- trek-dev (the Mac's and Linux's driver): which test files cargo said failed.
if "$python" -I -c 'import fcntl' 2>/dev/null; then
  targets() {
    "$python" -I -c '
import importlib.machinery, importlib.util, sys
loader = importlib.machinery.SourceFileLoader("trek_dev", sys.argv[1])
module = importlib.util.module_from_spec(importlib.util.spec_from_loader("trek_dev", loader))
sys.modules["trek_dev"] = module
loader.exec_module(module)
print(",".join(module.failed_targets(sys.stdin.read())))' "$ROOT/.agents/skills/verify-trek/scripts/trek-dev"
  }
  same "every failed test file of a run that went on" "$(printf '%s\n' "test result: FAILED." "" "error: 2 targets failed:" '    `-p one --test first`' '    `-p two --lib`' | targets)" "-p one --test first,-p two --lib"
  same "the only one" "$(printf '%s\n' 'error: test failed, to rerun pass `-p one --lib`' | targets)" "-p one --lib"
  same "none in a build error" "$(printf '%s\n' 'error[E0425]: cannot find value `x`' 'error: could not compile `one`' | targets)" ""
  has "check runs every test file" "$(grep -c -- '"test", "--locked", \*chosen, "--no-fail-fast"' "$ROOT/.agents/skills/verify-trek/scripts/trek-dev")" 1
  has "and every crate when it runs them all" "$(grep -c -- 'chosen = \["--workspace"\] if scope\["full"\]' "$ROOT/.agents/skills/verify-trek/scripts/trek-dev")" 1
fi

if [ "$fails" -gt 0 ]; then echo "$fails failed"; exit 1; fi
echo "all passed"
