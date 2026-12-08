#!/bin/sh
# Build Trek for the simulator, then launch it in demo mode and screenshot one screen.
#   ios/scripts/shoot.sh <out.png> [launch args…]     e.g. shoot.sh /tmp/a.png -TrekOpen t-flaky
# Env: SIM (a name or a UDID; default "iPhone 18 Pro"), DD (derived data, default /tmp/trek-ios-dd), BUILD=0 to skip the build, WAIT seconds before the shot (default 3),
#      DEMO=0 to start unpaired (the pairing screen) instead of in demo mode, DEMO=live to launch as
#      is (keeping a paired Mac), TAP an element's accessibility label to tap before the shot
#      (with AXe, e.g. an answer to a question), SWIPE "x1 y1 x2 y2" to drag before the shot (points).
set -eu
cd "$(dirname "$0")/.."
SIM="${SIM:-iPhone 18 Pro}"
OUT="$1"; shift
DD="${DD:-/tmp/trek-ios-dd}"
if [ "${BUILD:-1}" = 1 ]; then
  # A UDID names one simulator; a name may stand for one per installed iOS version.
  case "$SIM" in
    ????????-????-????-????-????????????) DEST="platform=iOS Simulator,id=$SIM" ;;
    *) DEST="platform=iOS Simulator,name=$SIM" ;;
  esac
  xcodebuild -project Trek.xcodeproj -scheme Trek -destination "$DEST" \
    -derivedDataPath "$DD" build -quiet
fi
xcrun simctl boot "$SIM" 2>/dev/null || true
xcrun simctl bootstatus "$SIM" -b >/dev/null
xcrun simctl status_bar "$SIM" override --time 9:41 --batteryState charged --batteryLevel 100 --cellularBars 4 --wifiBars 3 --operatorName '' 2>/dev/null || true
xcrun simctl install "$SIM" "$DD/Build/Products/Debug-iphonesimulator/Trek.app"
xcrun simctl terminate "$SIM" dev.trek.TrekMobile 2>/dev/null || true
if [ "${DEMO:-1}" = 1 ]; then
  xcrun simctl launch "$SIM" dev.trek.TrekMobile -TrekDemo YES "$@" >/dev/null
elif [ "${DEMO}" = live ]; then
  xcrun simctl launch "$SIM" dev.trek.TrekMobile "$@" >/dev/null
else
  xcrun simctl launch "$SIM" dev.trek.TrekMobile -TrekReset YES "$@" >/dev/null
fi
sleep "${WAIT:-3}"
if [ -n "${TAP:-}${SWIPE:-}" ]; then
  udid="$(xcrun simctl list devices booted -j | python3 -c 'import json,sys; n=sys.argv[1]; print(next(d["udid"] for r in json.load(sys.stdin)["devices"].values() for d in r if n in (d["udid"], d["name"])))' "$SIM")"
  [ -z "${TAP:-}" ] || axe tap --label "$TAP" --wait-timeout 5 --udid "$udid" >/dev/null
  if [ -n "${SWIPE:-}" ]; then
    set -- $SWIPE # x1 y1 x2 y2, in points; slow, so it doesn't fling
    axe swipe --start-x "$1" --start-y "$2" --end-x "$3" --end-y "$4" --duration 1.5 --delta 10 --udid "$udid" >/dev/null
  fi
  sleep 1
fi
xcrun simctl io "$SIM" screenshot "$OUT" >/dev/null
echo "$OUT"
