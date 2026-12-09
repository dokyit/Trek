#!/bin/sh
# Capture the App Store screenshots from the demo: iPhone 6.9" (1320 x 2868) and iPad 13"
# (2064 x 2752), into ios/screenshots/appstore/{iphone-6.9,ipad-13}/, each captioned by
# appstore-captions.swift (the raw captures stay in $RAW, default /tmp/trek-appstore-raw). The order
# is the order they go up in App Store Connect (the first three are what a search result shows).
#   ios/scripts/appstore-screenshots.sh
# Env: IPHONE, IPAD (simulator names; the newest iOS of each is used), BUILD=0 to skip building,
#   ONLY (space-separated <device dir>/<file> to retake only those).
# Boot the simulators first and wait for the load to settle (a fresh iOS boot spikes it for minutes).
set -eu
cd "$(dirname "$0")"
ROOT="$(cd .. && pwd)/screenshots/appstore"
RAW="${RAW:-/tmp/trek-appstore-raw}"
CAPTION="$RAW/appstore-captions"
mkdir -p "$RAW"
swiftc -O appstore-captions.swift -o "$CAPTION"
udid() {
  xcrun simctl list devices available -j | python3 -c '
import json, sys
name = sys.argv[1]
best = None
for runtime, devices in json.load(sys.stdin)["devices"].items():
    version = tuple(int(x) for x in runtime.rsplit(".", 1)[-1].split("-")[1:] if x.isdigit())
    for d in devices:
        if d["name"] == name and (best is None or version > best[0]):
            best = (version, d["udid"])
print(best[1] if best else "")' "$1"
}
shoot() { # <device dir> <udid> <file> <headline> <line> <dot 0|1> [launch args…]
  dir="$1"; sim="$2"; file="$3"; headline="$4"; line="$5"; dot="$6"; shift 6
  # ONLY="iphone-6.9/06-basecamp.png ipad-13/05-basecamp.png" retakes just those.
  if [ -n "${ONLY:-}" ]; then
    case " $ONLY " in *" $dir/$file "*) ;; *) TAP= SWIPE=; return 0 ;; esac
  fi
  mkdir -p "$RAW/$dir"
  SIM="$sim" BUILD="$build" TAP="${TAP:-}" SWIPE="${SWIPE:-}" WAIT="${WAIT:-6}" ./shoot.sh "$RAW/$dir/$file" "$@"
  build=0 TAP= SWIPE= # sh keeps a variable set before a function call, so clear it for the next shot
  case "$dir" in iphone-6.9) size="1320 2868" ;; *) size="2064 2752" ;; esac
  # shellcheck disable=SC2086 # size is two arguments
  "$CAPTION" "$RAW/$dir/$file" "$ROOT/$dir/$file" $size "$headline" "$line" "$dot" >/dev/null
}
check() { # <device dir> <width> <height>
  for f in "$ROOT/$1"/*.png; do
    size="$(sips -g pixelWidth -g pixelHeight "$f" | awk '/pixel/ {print $2}' | paste -sd x -)"
    [ "$size" = "$2x$3" ] || { echo "$f is $size, not $2x$3" >&2; exit 1; }
  done
}

PHONE="$(udid "${IPHONE:-iPhone 18 Pro Max}")"
PAD="$(udid "${IPAD:-iPad Pro 13-inch (M5)}")"
[ -n "$PHONE" ] && [ -n "$PAD" ] || { echo "No such simulator (IPHONE, IPAD)" >&2; exit 1; }
# A full run starts clean (frames dropped from the list go); ONLY keeps the rest.
[ -n "${ONLY:-}" ] || rm -rf "$ROOT/iphone-6.9" "$ROOT/ipad-13"
mkdir -p "$ROOT/iphone-6.9" "$ROOT/ipad-13"

build="${BUILD:-1}"
# Light on the navy ground, tool groups open so a short thread fills its screen. The question
# is shot with an answer picked, so its Answer button is live.
D=iphone-6.9
shoot $D "$PHONE" 01-inbox.png "Every agent, one inbox" "Threads from Trek on your Mac, with what needs you on top." 0 -TrekAppearance light
shoot $D "$PHONE" 02-approval.png "Allow it, or don’t" "A command waits on you. Answer it from wherever you are." 1 -TrekAppearance light -TrekOpen t-flaky -TrekExpand YES
TAP=Postgres shoot $D "$PHONE" 03-question.png "Answer the question" "Pick an option and the agent carries on." 1 -TrekAppearance light -TrekOpen t-ratelimit -TrekExpand YES
SWIPE="200 420 200 470" shoot $D "$PHONE" 04-plan.png "Approve the plan" "Read it first, then start it or send it back." 1 -TrekAppearance light -TrekOpen t-settings -TrekExpand YES
shoot $D "$PHONE" 05-sub-agents.png "Watch it work" "Each step and sub-agent, live from your Mac." 0 -TrekAppearance light -TrekOpen t-inbox
shoot $D "$PHONE" 06-basecamp.png "Today, at a glance" "What needs you, what’s done, what it cost." 0 -TrekAppearance light -TrekTab basecamp
check $D 1320 2868

# The same simulator build runs on the iPad: only the device changes.
# The sidebar on the first only; the rest give the thread the width.
D=ipad-13
shoot $D "$PAD" 01-inbox-approval.png "Every agent, one inbox" "Every thread from Trek on your Mac, next to the one you’re reading." 0 -TrekAppearance light -TrekOpen t-flaky -TrekExpand YES
TAP=Postgres shoot $D "$PAD" 02-question.png "Answer the question" "Pick an option and the agent carries on." 1 -TrekAppearance light -TrekOpen t-ratelimit -TrekExpand YES -TrekSidebar hidden
TAP="Show the whole plan" shoot $D "$PAD" 03-plan.png "Approve the plan" "Read it first, then start it or send it back." 1 -TrekAppearance light -TrekOpen t-settings -TrekExpand YES -TrekSidebar hidden
shoot $D "$PAD" 04-sub-agents.png "Watch it work" "Each step and sub-agent, live from your Mac." 0 -TrekAppearance light -TrekOpen t-inbox -TrekSidebar hidden
shoot $D "$PAD" 05-basecamp.png "Today, at a glance" "What needs you, what’s done, what it cost." 0 -TrekAppearance light -TrekTab basecamp -TrekSidebar hidden
check $D 2064 2752
echo "App Store screenshots in $ROOT"
