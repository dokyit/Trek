#!/bin/bash
# Builds the iPhone app and runs its tests on one simulator, as CI's "iPhone app (build, tests)" job
# does (.github/workflows/ci.yml, docs/CI.md):
#
#   ios/scripts/ci-test.sh build <simulator udid> <derived data>
#   ios/scripts/ci-test.sh test  <simulator udid> <derived data>
#
# `test` runs what `build` left, prints each test as it ends and, when any fails, lists the failed
# ones by name with what they expected, last in the log (and as annotations on GitHub).
set -euo pipefail
[ $# = 3 ] || { sed -n '2,9p' "$0" >&2; exit 2; }
what=$1 sim=$2 dd=$3
cd "$(dirname "$0")/.."

args=(
  -project Trek.xcodeproj -scheme Trek -destination "platform=iOS Simulator,id=$sim" -derivedDataPath "$dd"
  # The versions in Package.resolved, and their macros and plugins without the question Xcode asks.
  -onlyUsePackageVersionsFromResolvedFile -skipMacroValidation -skipPackagePluginValidation
  # Signed to run locally: the keychain test needs the app's entitlements.
  CODE_SIGN_IDENTITY=-
  COMPILER_INDEX_STORE_ENABLE=NO
  # No debug info, as in CI's Rust builds: a failing test names its file and line without it.
  GCC_GENERATE_DEBUGGING_SYMBOLS=NO DEBUG_INFORMATION_FORMAT=
  # The app has no shaders of its own, and MLX (whose shaders these are) can't run a model in a
  # simulator: left out, so the build needs no Metal toolchain.
  'EXCLUDED_SOURCE_FILE_NAMES=*.metal'
  # Every device's pictures, as a build for any simulator has them: a build for one iPhone leaves
  # the iPad's background art out, and the tests of that art read it (CalmArtTests).
  ENABLE_ONLY_ACTIVE_RESOURCES=NO
)

case $what in
  build)
    xcodebuild build-for-testing -quiet "${args[@]}"
    ;;
  test)
    result="$dd/ci-test.xcresult"
    rm -rf "$result"
    status=0
    # One test at a time: nearly all of them run on the main thread, so 900 started together only wait
    # for each other, and on a slow or busy Mac the ones that wait for something (a page to show, a
    # server on this device to answer) ran out of time.
    # From the built bundle, not the project, whose packages it would work out again. And no diagnosis
    # of the whole system after a failure: it takes minutes, and the names are enough. Nor the system's
    # own log lines (OS_ACTIVITY_MODE): thousands, streamed out of the simulator as the tests run.
    TEST_RUNNER_OS_ACTIVITY_MODE=disable xcodebuild test-without-building -xctestrun "$dd"/Build/Products/*.xctestrun \
      -destination "platform=iOS Simulator,id=$sim" -parallel-testing-enabled NO \
      -collect-test-diagnostics never -resultBundlePath "$result" || status=$?
    xcrun xcresulttool get test-results summary --path "$result" > "$dd/ci-test.json" || {
      echo "No test results: the run ended before its tests did (exit $status)."
      exit 1
    }
    python3 - "$dd/ci-test.json" "$status" <<'EOF' || status=1
import json, os, sys

with open(sys.argv[1], encoding='utf-8') as f:
    s = json.load(f)
print(f"\n{s['totalTestCount']} tests: {s['passedTests']} passed, {s['failedTests']} failed, {s['skippedTests']} skipped")
if not s['passedTests']:
    sys.exit('No test passed: did any run?')
for t in s['testFailures']:
    name, why = t.get('testIdentifierString') or t['testName'], t['failureText'].strip()
    print(f'FAILED {name}\n    ' + why.replace('\n', '\n    '))
    if os.environ.get('GITHUB_ACTIONS'):
        text = why.replace('%', '%25').replace('\r', '%0D').replace('\n', '%0A')
        print(f'::error title=iPhone test failed::{name}: {text}')
if s['failedTests']:
    sys.exit(1)
if sys.argv[2] != '0':
    sys.exit(f'No test failed, but xcodebuild did (exit {sys.argv[2]}): its reason is above the summary.')
EOF
    exit "$status"
    ;;
  *) echo "ci-test.sh: build or test, not $what" >&2; exit 2 ;;
esac
