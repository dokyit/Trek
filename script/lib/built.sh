# When the code a release is built from was committed (POSIX sh: sourced by release.sh,
# release-linux.sh and release.yml; script/release.ps1 says the same in PowerShell).
#
# The updater orders releases by it, not by their versions alone: a nightly's pre-release
# ("nightly.20261211") sorts after every beta of its version, so a beta cut later the same day
# looked older to a nightly, and a nightly older than a beta looked newer to it. Each release
# compiles it in (TREK_BUILT, read by trek_core::update::built) and its minisign signature's trusted
# comment carries it as "built=<seconds>" (signed with the archive, so a manifest can't pass an old
# build off as new): crates/trek-core/src/update.rs, `Build`.
#
#   trek_built    Unix seconds, on stdout; fails when it can't tell
#
# It's the newest commit that isn't a "Release v<version>" bump: a stable release's bump commit and
# the commit a beta's or nightly's tag points at only set the version, so the release of a beta's
# commit says the same time as the beta, and the platforms of one release all say the same.
# TREK_BUILT already set is kept: release.yml works it out once (its first job has the history for
# it) and hands it to every platform's build.
trek_built() {
  built=${TREK_BUILT:-}
  if [ -z "$built" ]; then
    built=$(git log -1 --format=%ct --invert-grep --grep='^Release v[0-9]' HEAD 2>/dev/null) || built=""
  fi
  case $built in
    '' | *[!0-9]*)
      echo "can't tell when the code being released was committed (TREK_BUILT='$built'): run from a checkout with HEAD's history" >&2
      return 1
      ;;
  esac
  printf '%s\n' "$built"
}
