#!/bin/sh
# Archive Trek for iPhone and iPad, with its Live Activity, and upload it to App Store Connect
# (TestFlight first; the same build is the one submitted for review).
#   ios/scripts/testflight.sh
#
# Signing and upload use Trek's App Store Connect API key (App Store Connect › Users and Access ›
# Integrations › Team Keys, role App Manager), so no Apple Account has to be signed in to Xcode.
# Each has Trek's value as its default:
#   TREK_ASC_KEY_ID      the key's id (default 4XFA2MCMZM)
#   TREK_ASC_ISSUER_ID   the team's issuer id (default faad455c-1d5f-4256-a109-d63a6acd023e)
#   TREK_ASC_KEY_PATH    the AuthKey_<id>.p8 file (default ~/.trek-signing/AuthKey_<id>.p8; it is
#                        downloadable once: keep it out of the repo, mode 600)
#   TEAM                 the team id (default JARVVQ2RK3, Toby Justice Dokyi's individual team)
# With no key file there it falls back to the Apple Account in Xcode › Settings › Accounts.
# CI has the same key as the secrets APPLE_NOTARY_KEY, APPLE_NOTARY_KEY_ID, APPLE_NOTARY_ISSUER_ID.
# Optional: BUNDLE (default dev.trek.TrekMobile; the extensions are $BUNDLE.Activity and
#   $BUNDLE.Notify),
#   BUILD (build number; default the date and time, so each upload is newer),
#   TREK_APP_VERSION (x.y.z; default scripts/app-version.sh's, the newest desktop release: set it
#   when the App Store already has that version),
#   UPLOAD=0 (export a signed .ipa to $OUT/export instead of uploading), ACTIVITY=0 (leave the
#   Live Activity out), NOTIFY=0 (leave the notification extension out), OUT (default
#   /tmp/trek-testflight).
#
# Built with AppStore.xcconfig (TREK_APP_STORE): the update flow where a Mac installs the app is
# compiled out of a store build. Trek Driver is never part of it (it's a project of its own).
# The Trek scheme leaves the extension out on purpose (a free signing counts it as an app of its
# own: ios/README.md, "Live Activity"), so it's built here and put inside the archived app, and
# the export signs both for distribution.
# Notes from a Mac through iCloud (TrekCloud/CloudNotes.swift) need entitlements: iCloud
# (CloudKit) and push for the app, iCloud for TrekNotify, the extension that rewords them. The
# archive is built unsigned (signing it in Xcode would need a development profile, which Apple
# only makes for a team with a registered device), then signed here ad hoc with Trek.entitlements
# and TrekNotify.entitlements so it carries them, and the export re-signs the app and its
# extensions with the team's Apple Distribution certificate and the App Store profiles, keeping
# the entitlements those profiles grant. The App IDs need iCloud with the iCloud.dev.trek.Trek
# container and push (ios/docs/APP_STORE.md, "iCloud").
set -eu
cd "$(dirname "$0")/.."

# A build from a branch behind main would drop features main already has for everyone who
# updates (0.4.79's 202612071501 lacked This iPhone). Upload only what contains origin/main.
if [ "${TREK_ALLOW_BEHIND_MAIN:-0}" != 1 ]; then
  git fetch -q origin main || { echo "testflight: couldn't fetch origin/main to check this build has it" >&2; exit 1; }
  if ! git merge-base --is-ancestor origin/main HEAD; then
    echo "testflight: this branch is behind origin/main ($(git rev-list --count HEAD..origin/main) commits); rebase on it first, so the build keeps every merged feature" >&2
    exit 1
  fi
  if [ -n "$(git status --porcelain -- . ../crates 2>/dev/null)" ]; then
    echo "testflight: uncommitted changes under ios/ or crates/; commit them so the build matches a commit" >&2
    exit 1
  fi
fi

# App Store processing rejects App Intent text that names an Apple product (ITMS-90626: a
# description "cannot contain 'mac'"), and says so only by email after the upload. Catch it here.
if grep -rn -E '(IntentDescription|LocalizedStringResource|static (let|var) title)[^"]*"[^"]*\b([Mm]ac|iPhone|iPad|Apple|Siri)\b' Trek TrekShared TrekActivity TrekCloud TrekNotify 2>/dev/null; then
  echo "testflight: App Intent text above names an Apple product; App Store processing rejects it (ITMS-90626)" >&2
  exit 1
fi

# The key's arguments, as "$@" (a path may hold spaces).
TREK_ASC_KEY_ID="${TREK_ASC_KEY_ID:-4XFA2MCMZM}"
TREK_ASC_ISSUER_ID="${TREK_ASC_ISSUER_ID:-faad455c-1d5f-4256-a109-d63a6acd023e}"
TREK_ASC_KEY_PATH="${TREK_ASC_KEY_PATH:-$HOME/.trek-signing/AuthKey_$TREK_ASC_KEY_ID.p8}"
TEAM="${TEAM:-JARVVQ2RK3}"
set --
if [ -f "$TREK_ASC_KEY_PATH" ]; then
  set -- -authenticationKeyPath "$TREK_ASC_KEY_PATH" -authenticationKeyID "$TREK_ASC_KEY_ID" -authenticationKeyIssuerID "$TREK_ASC_ISSUER_ID"
else
  echo "No API key at $TREK_ASC_KEY_PATH: signing with the Apple Account in Xcode." >&2
fi
BUNDLE="${BUNDLE:-dev.trek.TrekMobile}"
BUILD="${BUILD:-$(date +%Y%m%d%H%M)}"
# The app's version is the newest Trek release this checkout contains, as x.y.z (a beta's
# 0.4.79-beta.2, or main after it, is 0.4.79; never older than Cargo.toml's): the "Trek release
# version" phase sets the same in the app (scripts/app-version.sh). The extension must carry the
# same version and build, or App Store Connect refuses the upload.
VERSION="$(sh scripts/app-version.sh ..)"
OUT="${OUT:-/tmp/trek-testflight}"
ARCHIVE="$OUT/Trek.xcarchive"
# Settings › Send feedback posts to PostHog with the project key the Mac's releases use (a public,
# add-only key: docs/PRIVACY.md), the repository variable TREK_POSTHOG_KEY. A store build without it
# could only copy the report, and the App Privacy answers say feedback is collected.
TREK_POSTHOG_KEY="${TREK_POSTHOG_KEY:-$(gh variable get TREK_POSTHOG_KEY 2>/dev/null || true)}"
case "$TREK_POSTHOG_KEY" in
  phc_*) ;;
  *) echo "testflight: no PostHog key (set TREK_POSTHOG_KEY, or sign in to gh to read the repository variable)" >&2; exit 1 ;;
esac
rm -rf "$OUT"; mkdir -p "$OUT"
echo "Team $TEAM, bundle $BUNDLE, version $VERSION ($BUILD), $( [ $# -gt 0 ] && echo "API key $TREK_ASC_KEY_ID" || echo "Xcode's account")"

# TREK_CLOUD_PUSH: this build is signed with iCloud, so the app and TrekNotify may use it.
SIGNING="DEVELOPMENT_TEAM=$TEAM CODE_SIGNING_ALLOWED=NO CURRENT_PROJECT_VERSION=$BUILD MARKETING_VERSION=$VERSION TREK_CLOUD_PUSH=YES TREK_POSTHOG_KEY=$TREK_POSTHOG_KEY ${TREK_APP_VERSION:+TREK_APP_VERSION=$TREK_APP_VERSION}"
# shellcheck disable=SC2086 # SIGNING is a list of arguments
xcodebuild archive -project Trek.xcodeproj -scheme Trek -configuration Release \
  -destination 'generic/platform=iOS' -archivePath "$ARCHIVE" \
  -xcconfig AppStore.xcconfig PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE" $SIGNING -quiet
APP="$ARCHIVE/Products/Applications/Trek.app"
# The same, read from what the build extracted (titles, prompts, phrases, short titles), which is
# what App Store processing reads: the grep above sees only one line of source at a time.
python3 scripts/intent-words.py "$APP" || {
  echo "testflight: App Intent text above names an Apple product; App Store processing rejects it (ITMS-90626)" >&2
  exit 1
}
# What the archived app carries (its build phase may have set them): the extension must match.
VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Info.plist")"
BUILD="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$APP/Info.plist")"
SIGNING="DEVELOPMENT_TEAM=$TEAM CODE_SIGNING_ALLOWED=NO CURRENT_PROJECT_VERSION=$BUILD MARKETING_VERSION=$VERSION TREK_CLOUD_PUSH=YES TREK_POSTHOG_KEY=$TREK_POSTHOG_KEY ${TREK_APP_VERSION:+TREK_APP_VERSION=$TREK_APP_VERSION}"

if [ "${ACTIVITY:-1}" = 1 ]; then
  DD="$OUT/activity-dd"
  # shellcheck disable=SC2086
  xcodebuild build -project Trek.xcodeproj -scheme TrekActivity -configuration Release \
    -destination 'generic/platform=iOS' -derivedDataPath "$DD" \
    -xcconfig AppStore.xcconfig PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE.Activity" $SIGNING -quiet
  mkdir -p "$APP/PlugIns"
  cp -R "$DD/Build/Products/Release-iphoneos/TrekActivity.appex" "$APP/PlugIns/"
  if [ -d "$DD/Build/Products/Release-iphoneos/TrekActivity.appex.dSYM" ]; then
    cp -R "$DD/Build/Products/Release-iphoneos/TrekActivity.appex.dSYM" "$ARCHIVE/dSYMs/"
  fi
  echo "Live Activity embedded: $(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/PlugIns/TrekActivity.appex/Info.plist")"
fi

if [ "${NOTIFY:-1}" = 1 ]; then
  DD="$OUT/notify-dd"
  # shellcheck disable=SC2086
  xcodebuild build -project Trek.xcodeproj -scheme TrekNotify -configuration Release \
    -destination 'generic/platform=iOS' -derivedDataPath "$DD" \
    -xcconfig AppStore.xcconfig PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE.Notify" $SIGNING -quiet
  mkdir -p "$APP/PlugIns"
  cp -R "$DD/Build/Products/Release-iphoneos/TrekNotify.appex" "$APP/PlugIns/"
  if [ -d "$DD/Build/Products/Release-iphoneos/TrekNotify.appex.dSYM" ]; then
    cp -R "$DD/Build/Products/Release-iphoneos/TrekNotify.appex.dSYM" "$ARCHIVE/dSYMs/"
  fi
  echo "Notification extension embedded: $(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/PlugIns/TrekNotify.appex/Info.plist")"
fi

# The entitlements the export keeps: each extension first, then the app around them.
for EXT in "$APP"/PlugIns/*.appex; do
  [ -d "$EXT" ] || continue
  case "$(basename "$EXT")" in
    TrekNotify.appex) codesign --force --sign - --entitlements TrekNotify.entitlements "$EXT" ;;
    *) codesign --force --sign - "$EXT" ;;
  esac
done
codesign --force --sign - --entitlements Trek.entitlements "$APP"

DESTINATION=upload
[ "${UPLOAD:-1}" = 1 ] || DESTINATION="export"
# With the key, sign by hand: the App Manager role can't use Apple's cloud-managed certificates,
# which an automatic export asks for. asc-profiles.mjs makes or reuses an App Store profile for
# each bundle id, with the Apple Distribution certificate in this keychain.
if [ $# -gt 0 ]; then
  IDS="$BUNDLE"
  [ "${ACTIVITY:-1}" = 1 ] && IDS="$IDS $BUNDLE.Activity"
  [ "${NOTIFY:-1}" = 1 ] && IDS="$IDS $BUNDLE.Notify"
  export TREK_ASC_KEY_ID TREK_ASC_ISSUER_ID TREK_ASC_KEY_PATH
  # shellcheck disable=SC2086 # IDS is a list of bundle ids
  # Its own step: in a pipe, a failure here wouldn't stop the script.
  PROFILES="$(node scripts/asc-profiles.mjs $IDS)"
  PROFILES="$(printf '%s\n' "$PROFILES" | sed 's|^\(.*\)=\(.*\)$|    <key>\1</key><string>\2</string>|')"
  SIGNING_OPTIONS="  <key>signingStyle</key><string>manual</string>
  <key>signingCertificate</key><string>Apple Distribution</string>
  <key>provisioningProfiles</key><dict>
$PROFILES
  </dict>"
else
  SIGNING_OPTIONS="  <key>signingStyle</key><string>automatic</string>"
fi
cat > "$OUT/ExportOptions.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>$DESTINATION</string>
  <key>teamID</key><string>$TEAM</string>
$SIGNING_OPTIONS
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
