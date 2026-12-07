#!/bin/sh
# Capture the App Store screenshots from the demo: iPhone 6.9" (1320 x 2868) and iPad 13"
# (2064 x 2752), into ios/screenshots/appstore/{iphone-6.9,ipad-13}/. The order is the order
# they go up in App Store Connect (the first three are what a search result shows).
#   ios/scripts/appstore-screenshots.sh
# Env: IPHONE, IPAD (simulator names; the newest iOS of each is used), BUILD=0 to skip building.
# Boot the simulators first and wait for the load to settle (a fresh iOS boot spikes it for minutes).
set -eu
cd "$(dirname "$0")"
ROOT="$(cd .. && pwd)/screenshots/appstore"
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
shoot() { # <device dir> <udid> <file> [launch args…]
  dir="$1"; sim="$2"; file="$3"; shift 3
  SIM="$sim" BUILD="$build" WAIT="${WAIT:-6}" ./shoot.sh "$ROOT/$dir/$file" "$@"
  build=0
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
rm -rf "$ROOT/iphone-6.9" "$ROOT/ipad-13"; mkdir -p "$ROOT/iphone-6.9" "$ROOT/ipad-13"

build="${BUILD:-1}"
D=iphone-6.9
shoot $D "$PHONE" 01-inbox.png -TrekAppearance light
shoot $D "$PHONE" 02-approval.png -TrekAppearance light -TrekOpen t-flaky
shoot $D "$PHONE" 03-plan.png -TrekAppearance dark -TrekOpen t-settings
shoot $D "$PHONE" 04-sub-agents.png -TrekAppearance dark -TrekOpen t-inbox
shoot $D "$PHONE" 05-question.png -TrekAppearance light -TrekOpen t-ratelimit
shoot $D "$PHONE" 06-basecamp.png -TrekAppearance dark -TrekTab basecamp
check $D 1320 2868

# The same simulator build runs on the iPad: only the device changes.
D=ipad-13
shoot $D "$PAD" 01-inbox-approval.png -TrekAppearance light -TrekOpen t-flaky
shoot $D "$PAD" 02-plan.png -TrekAppearance dark -TrekOpen t-settings
shoot $D "$PAD" 03-sub-agents.png -TrekAppearance light -TrekOpen t-inbox
shoot $D "$PAD" 04-question.png -TrekAppearance dark -TrekOpen t-ratelimit
shoot $D "$PAD" 05-basecamp.png -TrekAppearance light -TrekTab basecamp
check $D 2064 2752
echo "App Store screenshots in $ROOT"
