#!/bin/sh
# Archive Trek for iPhone and iPad, with its Live Activity, and upload it to App Store Connect
# (TestFlight first; the same build is the one submitted for review).
#   ios/scripts/testflight.sh
#
# Signing and upload use an App Store Connect API key (App Store Connect › Users and Access ›
# Integrations › Team Keys; role Admin, or App Manager once the certificates exist), so no Apple
# Account has to be signed in to Xcode:
#   TREK_ASC_KEY_ID      the key's id (10 characters)
#   TREK_ASC_ISSUER_ID   the team's issuer id (a UUID, above the keys list)
#   TREK_ASC_KEY_PATH    the AuthKey_<id>.p8 file (downloadable once: keep it out of the repo)
#   TEAM                 the team id (10 characters, Membership details at developer.apple.com)
# Without the three TREK_ASC_* it falls back to the Apple Account in Xcode › Settings › Accounts,
# and TEAM defaults to the first paid team Xcode knows.
# Optional: BUNDLE (default dev.trek.TrekMobile; the extension is $BUNDLE.Activity),
#   BUILD (build number; default the date and time, so each upload is newer),
#   UPLOAD=0 (export a signed .ipa to $OUT/export instead of uploading), ACTIVITY=0 (leave the
#   Live Activity out), OUT (default /tmp/trek-testflight).
#
# Built with AppStore.xcconfig (TREK_APP_STORE): the update flow where a Mac installs the app is
# compiled out of a store build. Trek Driver is never part of it (it's a project of its own).
# The Trek scheme leaves the extension out on purpose (a free signing counts it as an app of its
# own: ios/README.md, "Live Activity"), so it's built here and put inside the archived app, and
# the export signs both for distribution.
set -eu
cd "$(dirname "$0")/.."

# The key's arguments, as "$@" (a path may hold spaces).
set --
if [ -n "${TREK_ASC_KEY_ID:-}${TREK_ASC_ISSUER_ID:-}${TREK_ASC_KEY_PATH:-}" ]; then
  : "${TREK_ASC_KEY_ID:?set TREK_ASC_KEY_ID too}" "${TREK_ASC_ISSUER_ID:?set TREK_ASC_ISSUER_ID too}" "${TREK_ASC_KEY_PATH:?set TREK_ASC_KEY_PATH too}"
  [ -f "$TREK_ASC_KEY_PATH" ] || { echo "No key file at $TREK_ASC_KEY_PATH" >&2; exit 1; }
  set -- -authenticationKeyPath "$TREK_ASC_KEY_PATH" -authenticationKeyID "$TREK_ASC_KEY_ID" -authenticationKeyIssuerID "$TREK_ASC_ISSUER_ID"
  : "${TEAM:?set TEAM to the team id, which the API key does not name}"
fi
TEAM="${TEAM:-$(defaults read com.apple.dt.Xcode IDEProvisioningTeamByIdentifier 2>/dev/null \
  | awk '/isFreeProvisioningTeam = 0/ {paid=1} /teamID =/ && paid {gsub(/[;"]/,"",$3); print $3; exit}')}"
if [ -z "$TEAM" ]; then
  echo "No paid team: set TEAM and the TREK_ASC_* key (or sign in to Xcode › Settings › Accounts)." >&2
  exit 1
fi
BUNDLE="${BUNDLE:-dev.trek.TrekMobile}"
BUILD="${BUILD:-$(date +%Y%m%d%H%M)}"
# The app's version is Trek's (the "Version from Cargo.toml" phase sets it in the app); the
# extension must carry the same version and build, or App Store Connect refuses the upload.
VERSION="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)"
OUT="${OUT:-/tmp/trek-testflight}"
ARCHIVE="$OUT/Trek.xcarchive"
rm -rf "$OUT"; mkdir -p "$OUT"
echo "Team $TEAM, bundle $BUNDLE, version $VERSION ($BUILD), $( [ $# -gt 0 ] && echo "API key $TREK_ASC_KEY_ID" || echo "Xcode's account")"

SIGNING="DEVELOPMENT_TEAM=$TEAM CODE_SIGN_STYLE=Automatic CURRENT_PROJECT_VERSION=$BUILD MARKETING_VERSION=$VERSION"
# shellcheck disable=SC2086 # SIGNING is a list of arguments
xcodebuild archive -project Trek.xcodeproj -scheme Trek -configuration Release \
  -destination 'generic/platform=iOS' -archivePath "$ARCHIVE" -allowProvisioningUpdates "$@" \
  -xcconfig AppStore.xcconfig PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE" $SIGNING -quiet
APP="$ARCHIVE/Products/Applications/Trek.app"
# What the archived app carries (its build phase may have set them): the extension must match.
VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Info.plist")"
BUILD="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$APP/Info.plist")"
SIGNING="DEVELOPMENT_TEAM=$TEAM CODE_SIGN_STYLE=Automatic CURRENT_PROJECT_VERSION=$BUILD MARKETING_VERSION=$VERSION"

if [ "${ACTIVITY:-1}" = 1 ]; then
  DD="$OUT/activity-dd"
  # shellcheck disable=SC2086
  xcodebuild build -project Trek.xcodeproj -scheme TrekActivity -configuration Release \
    -destination 'generic/platform=iOS' -derivedDataPath "$DD" -allowProvisioningUpdates "$@" \
    -xcconfig AppStore.xcconfig PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE.Activity" $SIGNING -quiet
  mkdir -p "$APP/PlugIns"
  cp -R "$DD/Build/Products/Release-iphoneos/TrekActivity.appex" "$APP/PlugIns/"
  if [ -d "$DD/Build/Products/Release-iphoneos/TrekActivity.appex.dSYM" ]; then
    cp -R "$DD/Build/Products/Release-iphoneos/TrekActivity.appex.dSYM" "$ARCHIVE/dSYMs/"
  fi
  # The app was signed before the extension went in: sign it again as the archive signed it, so
  # the archive is whole (the export then signs both for distribution).
  IDENTITY="$(codesign -dvv "$APP" 2>&1 | sed -n 's/^Authority=\(Apple Development: .*\)$/\1/p' | head -1)"
  ENTITLEMENTS="$OUT/Trek.entitlements"
  codesign -d --entitlements - --xml "$APP" > "$ENTITLEMENTS" 2>/dev/null
  codesign -f -s "$IDENTITY" --entitlements "$ENTITLEMENTS" --generate-entitlement-der "$APP"
  codesign --verify --deep --strict "$APP"
  echo "Live Activity embedded: $(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/PlugIns/TrekActivity.appex/Info.plist")"
fi

DESTINATION=upload
[ "${UPLOAD:-1}" = 1 ] || DESTINATION="export"
cat > "$OUT/ExportOptions.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>$DESTINATION</string>
  <key>teamID</key><string>$TEAM</string>
  <key>signingStyle</key><string>automatic</string>
  <key>uploadSymbols</key><true/>
  <key>manageAppVersionAndBuildNumber</key><false/>
</dict></plist>
PLIST
# shellcheck disable=SC2086
xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportOptionsPlist "$OUT/ExportOptions.plist" \
  -exportPath "$OUT/export" -allowProvisioningUpdates "$@"
if [ "$DESTINATION" = upload ]; then
  echo "Uploaded $VERSION ($BUILD). It shows in App Store Connect › TestFlight once Apple has processed it (usually 5–15 minutes)."
else
  echo "Signed for the App Store, not uploaded: $OUT/export"
fi
