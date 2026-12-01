#!/usr/bin/env bash
# Point the Homebrew cask (dokyit/homebrew-trek, Casks/trek.rb) at a release.
#
#   script/lib/bump-cask.sh <Casks/trek.rb> <version> <SHA256SUMS>
#
# Reads the two disk images' SHA-256s (Trek-<version>-darwin-{aarch64,x86_64}.dmg) from the
# release's SHA256SUMS and rewrites the cask's `version` and `sha256 arm:/intel:` lines in place.
# Prints "unchanged" when the cask already names that release. The release workflow's checksums
# job runs it (docs/INSTALL.md, "Homebrew").
set -euo pipefail

cask=${1:?cask file}
version=${2:?version}
sums=${3:?SHA256SUMS file}
version=${version#v}

sha_of() {
  local name=$1 sha
  sha=$(awk -v f="$name" '{ n = $2; sub(/^\*/, "", n) } n == f { print $1; exit }' "$sums")
  [[ $sha =~ ^[0-9a-f]{64}$ ]] || { echo "bump-cask: no SHA-256 for $name in $sums" >&2; exit 1; }
  echo "$sha"
}
arm=$(sha_of "Trek-$version-darwin-aarch64.dmg")
intel=$(sha_of "Trek-$version-darwin-x86_64.dmg")

grep -qE '^  version "[^"]+"$' "$cask" || { echo "bump-cask: no version line in $cask" >&2; exit 1; }
grep -qE '^  sha256 arm: +"[0-9a-f]{64}",$' "$cask" || { echo "bump-cask: no sha256 arm: line in $cask" >&2; exit 1; }
grep -qE '^ +intel: "[0-9a-f]{64}"$' "$cask" || { echo "bump-cask: no intel: line in $cask" >&2; exit 1; }

before=$(cat "$cask")
sed -E -i.bak \
  -e "s/^  version \"[^\"]+\"\$/  version \"$version\"/" \
  -e "s/^(  sha256 arm: +)\"[0-9a-f]{64}\",\$/\\1\"$arm\",/" \
  -e "s/^( +intel: )\"[0-9a-f]{64}\"\$/\\1\"$intel\"/" \
  "$cask"
rm -f "$cask.bak"
if [[ $(cat "$cask") == "$before" ]]; then
  echo "unchanged"
else
  echo "trek $version: arm $arm, intel $intel"
fi
