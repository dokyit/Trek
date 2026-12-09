#!/bin/zsh
# Tests for ios/scripts/phone-update.sh: what it says (`--status`, and the steps Trek reads when it
# runs it for the iPhone), against stand-ins for the iPhone (trek-mcp's `phone-device`), Xcode's
# devicectl, the installed Trek and the build tools, in a throwaway home folder. Nothing is built
# or installed. macOS only:
#
#   zsh ios/scripts/tests/phone-update.sh
set -u
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
SCRIPT="$ROOT/ios/scripts/phone-update.sh"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fails=0

# The stand-ins: an installed Trek whose trek-mcp answers as $STUB_* say, xcrun and pgrep.
APP="$WORK/Applications/Trek.app"
mkdir -p "$APP/Contents/MacOS" "$WORK/bin"
cat > "$APP/Contents/MacOS/trek-mcp" <<'EOF'
#!/bin/sh
case "$1 $2" in
  "phone-device list") printf '%s\n' "${STUB_LIST:-No iPhone connected.}" ;;
  "phone-device apps") [ -n "${STUB_APPS:-}" ] && printf '%s\n' "$STUB_APPS" ;;
  mac-update*) printf '%s\n' "${STUB_MAC:-Trek 0.4.27 is up to date}"; exit "${STUB_MAC_CODE:-0}" ;;
esac
exit 0
EOF
cat > "$WORK/bin/xcrun" <<'EOF'
#!/bin/sh
# devicectl: no devices, and no answer about apps, unless STUB_BUILT says how Trek got on the
# phone ("true": from Xcode; "false": from TestFlight or the App Store).
[ "$1 $2 $3" = "devicectl list devices" ] && exit 0
if [ "$1 $2 $3 $4" = "devicectl device info apps" ] && [ -n "${STUB_BUILT:-}" ]; then
  for last; do :; done
  printf '{"result":{"apps":[{"bundleIdentifier":"dev.trek.TrekMobile","version":"0.4.26","bundleVersion":"202612071015","builtByDeveloper":%s}]}}' "$STUB_BUILT" > "$last"
  exit 0
fi
exit 1
EOF
printf '#!/bin/sh\nexit 1\n' > "$WORK/bin/pgrep"   # no build running, Trek not open
chmod +x "$APP/Contents/MacOS/trek-mcp" "$WORK/bin/xcrun" "$WORK/bin/pgrep"
defaults write "$APP/Contents/Info" CFBundleShortVersionString 0.4.27

# Run it in the throwaway home; prints what it said, without the time stamps.
run() {  # args...
  HOME="$WORK/home" TREK_REPO="$ROOT" TREK_MAC_APP="$APP" TREK_MCP="$APP/Contents/MacOS/trek-mcp" \
    PHONE_UPDATE_PATH="$WORK/bin:/usr/bin:/bin:/usr/sbin:/sbin" zsh "$SCRIPT" "$@" | cut -c21-
}

check() {  # what, actual, expected
  if [[ "$2" == "$3" ]]; then
    print "ok    $1"
  else
    print "FAIL  $1"
    print "  expected: $3"
    print "  got:      $2"
    fails=$((fails + 1))
  fi
}

PHONE="00008140-00040C912E52801C"
UNTIL=$(date -r 4070908800 '+%F %R')
LIST="$PHONE  Test iPhone  iOS 26.1  iPhone17,1  USB"
mkdir -p "$WORK/home/Library/Application Support/dev.trek.phone-update"
# Signed until 2099, so only versions count.
print "expires=4070908800" > "$WORK/home/Library/Application Support/dev.trek.phone-update/installed"

out=$(STUB_LIST="No iPhone connected." run --status)
check "no iPhone: says so, and names no device" "$out" \
  "Mac: Trek 0.4.27 is up to date
no iPhone in reach (not plugged in, and not on this Wi-Fi or asleep too long)"

out=$(STUB_LIST="$LIST" run --status)
check "an iPhone that doesn't answer is named, and said not to answer" "$out" \
  "Mac: Trek 0.4.27 is up to date
the iPhone (Test iPhone) didn't answer (or Trek isn't installed on it): nothing to update"

out=$(STUB_LIST="$LIST" STUB_APPS="dev.trek.TrekMobile  Trek  0.4.26 (855)" run --status)
check "an older app on the iPhone is due" "$out" \
  "Mac: Trek 0.4.27 is up to date
would update: Trek 0.4.27 on this Mac, 0.4.26 on the iPhone (the iPhone (Test iPhone) has 0.4.26 (855), this Mac 0.4.27, signing good until $UNTIL)"

out=$(STUB_LIST="$LIST" STUB_APPS="dev.trek.TrekMobile  Trek  0.4.26 (202612071015)" STUB_BUILT=false run --status | tail -1)
check "an app from TestFlight is left to TestFlight, though older" "$out" \
  "the iPhone (Test iPhone) has Trek 0.4.26 (202612071015) from TestFlight or the App Store: it updates itself"

out=$(HOME="$WORK/home" TREK_REPO="$ROOT" TREK_MAC_APP="$APP" TREK_MCP="$APP/Contents/MacOS/trek-mcp" \
  PHONE_UPDATE_PATH="$WORK/bin:/usr/bin:/bin:/usr/sbin:/sbin" TREK_PHONE_UPDATE_EVENTS=1 \
  STUB_LIST="$LIST" STUB_APPS="dev.trek.TrekMobile  Trek  0.4.26 (202612071015)" STUB_BUILT=false \
  zsh "$SCRIPT" --asked | tail -1)
check "asked to update an app from TestFlight: says where it updates" "$out" \
  "@failed Trek on your iPhone comes from TestFlight: update it in the TestFlight app"

out=$(STUB_LIST="$LIST" STUB_APPS="dev.trek.TrekMobile  Trek  0.4.26 (855)" STUB_BUILT=true run --status | tail -1)
check "an app Xcode installed is still kept current" "${out%% \(*}" "would update: Trek 0.4.27 on this Mac, 0.4.26 on the iPhone"

out=$(STUB_LIST="$LIST" STUB_APPS="dev.trek.TrekMobile  Trek  0.4.27 (860)" run --status | tail -1)
check "the same version is up to date" "$out" \
  "up to date: the iPhone (Test iPhone) has 0.4.27 (860), this Mac 0.4.27, signing good until $UNTIL"

out=$(STUB_LIST="$LIST" STUB_APPS="dev.trek.TrekMobile  Trek  0.4.27 (860)" TREK_PHONE_TARGET=0.4.28 run --status | tail -1)
check "a release the phone was offered, newer than the Mac's, is due" "${out%%\ \(*}" \
  "would update: Trek 0.4.28 is out"

out=$(STUB_MAC="would install Trek 0.4.27 (Trek 0.4.26 is closed)" run --status | head -1)
check "this Mac's Trek is checked first" "$out" "Mac: would install Trek 0.4.27 (Trek 0.4.26 is closed)"

out=$(STUB_MAC="usage" STUB_MAC_CODE=2 run --status | head -1)
check "a Trek without mac-update is left to update while open" "$out" \
  "Mac: this Trek can't update itself while it's closed; it does when it's open"

out=$(TREK_MAC_UPDATE=0 run --status)
check "TREK_MAC_UPDATE=0 leaves this Mac's Trek be" "$out" \
  "no iPhone in reach (not plugged in, and not on this Wi-Fi or asleep too long)"

# Asked from Trek: the steps go to stdout, the log to its file, and the outcome is kept.
out=$(HOME="$WORK/home" TREK_REPO="$ROOT" TREK_MAC_APP="$APP" TREK_MCP="$APP/Contents/MacOS/trek-mcp" \
  PHONE_UPDATE_PATH="$WORK/bin:/usr/bin:/bin:/usr/sbin:/sbin" TREK_PHONE_UPDATE_EVENTS=1 \
  zsh "$SCRIPT" --asked)
check "asked with no iPhone in reach: fails in plain words" "$out" \
  "@failed Your Mac couldn't reach the iPhone: plug it in or join the same Wi-Fi"
last="$WORK/home/Library/Application Support/dev.trek.phone-update/last"
check "and keeps it for Settings" "$(grep -v '^at=' "$last")" \
  "result=failed
line=Your Mac couldn't reach the iPhone: plug it in or join the same Wi-Fi"
check "the log has it its own way" "$(tail -1 "$WORK/home/Library/Logs/trek-phone-update.log" | cut -c21-)" \
  "asked, but no iPhone in reach (not plugged in, and not on this Wi-Fi or asleep too long)"

# A run that holds the lock: busy while it's young, stuck past $STUCK (one install waited three
# hours on an iPhone that had left the Wi-Fi, and held every later update off).
LOCK="$WORK/home/Library/Application Support/dev.trek.phone-update/lock"
hold() {  # how long ago it began, in seconds
  sleep 300 &
  held=$!
  mkdir -p "$LOCK"
  print $held > "$LOCK/pid"
  print $(( $(date +%s) - $1 )) > "$LOCK/at"
}
hold 60
out=$(TREK_MAC_UPDATE=0 run)
check "a run that began a minute ago is busy" "$out" "already running ($held)"
kill -0 $held 2>/dev/null; check "and is left running" "$?" "0"
kill $held 2>/dev/null; rm -rf "$LOCK"

hold 3600
out=$(TREK_MAC_UPDATE=0 run --status)
check "asked what it would do, a stuck run is named and left" "$out" \
  "the update that began 60 min ago ($held) is stuck: the next update stops it and starts again"
kill -0 $held 2>/dev/null; check "and is still there" "$?" "0"
out=$(TREK_MAC_UPDATE=0 run)
check "a run that began an hour ago is stuck: stopped, and this one goes on" "$out" \
  "the update that began 60 min ago ($held) is stuck: stopping it and starting again
no iPhone in reach (not plugged in, and not on this Wi-Fi or asleep too long)"
kill -0 $held 2>/dev/null; check "the stuck run is gone" "$?" "1"
[[ -e "$LOCK" ]]; check "and the lock is free again" "$?" "1"

hold 3600
out=$(TREK_MAC_UPDATE=0 TREK_PHONE_UPDATE_STUCK=7200 run)
check "how long counts as stuck can be set" "$out" "already running ($held)"
kill $held 2>/dev/null; rm -rf "$LOCK"

# The install's time limit, by itself (nothing is installed here): the script's own `within`.
eval "$(sed -n '/^stop_tree() {/,/^}/p; /^within() {/,/^}/p' "$SCRIPT")"
began=$(date +%s)
within 1 sleep 30; code=$?
check "an install that doesn't finish is ended, and says 124" "$code" "124"
(( $(date +%s) - began < 10 )); check "within seconds of its limit" "$?" "0"
# What it started goes with it (xcrun starts devicectl; a build runs in a subshell).
within 1 sh -c 'sleep 41 & wait'; code=$?
check "an install that started something else is ended too" "$code" "124"
/usr/bin/pgrep -f "sleep 41" >/dev/null; check "and what it started is gone" "$?" "1"
within 5 sh -c 'exit 3'; check "one that fails in time keeps its own answer" "$?" "3"
within 5 true; check "one that finishes in time passed" "$?" "0"

if (( fails )); then
  print "$fails failed"
  exit 1
fi
print "all passed"
