#!/bin/sh
# Install Trek from the command line, on macOS or Linux.
#
#   curl -fsSL https://trekdesktop.com/install.sh | sh
#   curl -fsSL https://trekdesktop.com/install.sh | sh -s -- --dry-run
#
# It downloads Trek from the latest GitHub release (github.com/dokyit/Trek), checks the download's
# SHA-256 against the release's SHA256SUMS (or, for a release from before those, the digest GitHub
# keeps for each download), and installs it:
#   macOS   Trek.app into /Applications (~/Applications when that isn't writable)
#   Linux   the AppImage as ~/.local/bin/trek, with an app menu entry; it updates itself.
#           With --deb, the .deb through apt instead (asks for sudo unless run as root).
# Running it again does nothing when that version is installed already (--force reinstalls).
# It never asks for sudo unless --deb is given. docs/INSTALL.md has the details.
#
# Options (or the environment variable beside each):
#   --version <x.y.z>   a release other than the latest              TREK_VERSION
#   --dir <folder>      where to install: the folder Trek.app goes    TREK_INSTALL_DIR
#                       into on macOS, the AppImage's on Linux
#   --deb               Linux: install the .deb through apt
#   --dry-run           say what it would do, change nothing          TREK_DRY_RUN=1
#   --force             reinstall even when that version is installed
#   -h, --help          this help
set -eu

REPO=dokyit/Trek
REPO_URL="https://github.com/$REPO"
APP_ID=dev.trek.Trek

version=${TREK_VERSION:-}
dir=${TREK_INSTALL_DIR:-}
dry_run=${TREK_DRY_RUN:-0}
force=0
deb=0
tmp=

say() { printf '%s\n' "$*"; }
step() { printf '• %s\n' "$*"; }
die() {
  printf 'install.sh: %s\n' "$*" >&2
  exit 1
}
usage() {
  if [ -f "$0" ]; then
    sed -n '2,23p' "$0" | sed 's/^# \{0,1\}//'
  else
    say "Options: --version <x.y.z>, --dir <folder>, --deb (Linux), --dry-run, --force. See https://trekdesktop.com/install.sh"
  fi
}

while [ $# -gt 0 ]; do
  case $1 in
    --version) [ $# -ge 2 ] || die "--version needs a version"; version=$2; shift ;;
    --version=*) version=${1#*=} ;;
    --dir) [ $# -ge 2 ] || die "--dir needs a folder"; dir=$2; shift ;;
    --dir=*) dir=${1#*=} ;;
    --deb) deb=1 ;;
    --dry-run) dry_run=1 ;;
    --force) force=1 ;;
    -h | --help) usage; exit 0 ;;
    *) die "unknown option $1 (--help lists them)" ;;
  esac
  shift
done
version=${version#v}
case $dry_run in 1 | true | yes) dry_run=1 ;; *) dry_run=0 ;; esac

cleanup() { if [ -n "$tmp" ]; then rm -rf "$tmp"; fi; }
trap cleanup EXIT
trap 'exit 130' INT TERM

# --- What to download --------------------------------------------------------------------------

have() { command -v "$1" > /dev/null 2>&1; }

if have curl; then
  fetch() { curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$2" "$1"; }
  fetch_quiet() { curl -fsSL --proto '=https' --tlsv1.2 -o "$2" "$1" 2> /dev/null; }
  latest_tag() { curl -fsSLI --proto '=https' --tlsv1.2 -o /dev/null -w '%{url_effective}' "$REPO_URL/releases/latest"; }
elif have wget; then
  fetch() { wget -q --https-only -O "$2" "$1"; }
  fetch_quiet() { wget -q --https-only -O "$2" "$1" 2> /dev/null; }
  latest_tag() { wget --https-only --max-redirect=5 -S -O /dev/null "$REPO_URL/releases/latest" 2>&1 | sed -n 's/^ *[Ll]ocation: *//p' | tail -n 1 | tr -d '\r'; }
else
  die "needs curl or wget"
fi

if have sha256sum; then
  sha256() { sha256sum "$1" | cut -d ' ' -f 1; }
elif have shasum; then
  sha256() { shasum -a 256 "$1" | cut -d ' ' -f 1; }
else
  die "needs sha256sum or shasum to check the download"
fi

os=$(uname -s)
arch=$(uname -m)
case $arch in
  arm64 | aarch64) arch=aarch64 ;;
  x86_64 | amd64) arch=x86_64 ;;
  *) die "no Trek build for $arch processors (there are x86_64 and aarch64 builds)" ;;
esac
# An Intel shell under Rosetta on an Apple silicon Mac: the Mac's own build runs faster.
if [ "$os" = Darwin ] && [ "$arch" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2> /dev/null || echo 0)" = 1 ]; then
  arch=aarch64
fi

if [ -z "$version" ]; then
  url=$(latest_tag) || die "couldn't reach GitHub to find the latest release"
  version=${url##*/tag/}
  version=${version#v}
  case $version in "" | */*) die "couldn't tell the latest release from $url" ;; esac
fi
tag=v$version
base="$REPO_URL/releases/download/$tag"

case $os in
  Darwin)
    [ "$deb" = 0 ] || die "--deb is for Linux"
    asset="Trek-$version-darwin-$arch.app.tar.gz"
    ;;
  Linux)
    if [ "$deb" = 1 ]; then
      debarch=amd64
      [ "$arch" = aarch64 ] && debarch=arm64
      # Named with the release version (script/bundle-linux.sh: GitHub renames a ~ in a name).
      asset="trek_${version}_$debarch.deb"
    else
      asset="Trek-$version-linux-$arch.AppImage"
    fi
    ;;
  MINGW* | MSYS* | CYGWIN*) die "on Windows, run in PowerShell: irm https://trekdesktop.com/install.ps1 | iex" ;;
  *) die "no Trek build for $os (there are macOS, Windows and Linux builds)" ;;
esac

# --- What's installed already ------------------------------------------------------------------

installed_version() { # the version at $target, or nothing
  case $os in
    Darwin)
      plist="$target/Contents/Info.plist"
      if [ -f "$plist" ]; then plutil -extract CFBundleShortVersionString raw -o - "$plist" 2> /dev/null || true; fi
      ;;
    Linux)
      if [ "$deb" = 1 ]; then
        dpkg-query -W -f '${Version}' trek 2> /dev/null | tr '~' '-' || true
      elif [ -f "$target.version" ]; then
        cat "$target.version"
      fi
      ;;
  esac
}

case $os in
  Darwin)
    if [ -z "$dir" ]; then
      dir=/Applications
      [ -w "$dir" ] || dir="$HOME/Applications"
    fi
    target="$dir/Trek.app"
    ;;
  Linux)
    [ -n "$dir" ] || dir="$HOME/.local/bin"
    target="$dir/trek"
    [ "$deb" = 0 ] || target=/usr/lib/trek
    ;;
esac

now=$(installed_version)
say "Trek $version for $os $arch"
if [ "$now" = "$version" ] && [ "$force" = 0 ]; then
  step "Trek $version is installed already at $target: nothing to do (--force reinstalls)"
  exit 0
fi
[ -z "$now" ] || step "replaces Trek $now at $target"

if [ "$dry_run" = 1 ]; then
  step "would download $base/$asset"
  step "would check its SHA-256 against $base/SHA256SUMS"
  if [ "$deb" = 1 ]; then
    step "would install it with apt-get$([ "$(id -u)" = 0 ] || echo ' (through sudo)')"
  else
    step "would install it to $target"
  fi
  say "Dry run: nothing changed."
  exit 0
fi

# --- Download and check ------------------------------------------------------------------------

tmp=$(mktemp -d 2> /dev/null || mktemp -d -t trek-install)
step "downloading $asset"
fetch "$base/$asset" "$tmp/$asset" || die "couldn't download $base/$asset (is $version a Trek release with a build for $os $arch?)"

# The release's SHA256SUMS, or, for a release from before those, GitHub's own digest of the file.
want=
if fetch_quiet "$base/SHA256SUMS" "$tmp/SHA256SUMS"; then
  want=$(awk -v f="$asset" '{ n = $2; sub(/^\*/, "", n) } n == f { print $1; exit }' "$tmp/SHA256SUMS")
fi
if [ -z "$want" ] && fetch_quiet "https://api.github.com/repos/$REPO/releases/tags/$tag" "$tmp/release.json"; then
  # Each asset's "name" comes before its "digest" ("sha256:<hex>").
  want=$(awk -v f="$asset" '
    index($0, "\"name\": \"" f "\"") { found = 1; next }
    found && /"name":/ { found = 0 }
    found && /"digest":/ { if (match($0, /sha256:[0-9a-f]+/)) print substr($0, RSTART + 7, RLENGTH - 7); exit }
  ' "$tmp/release.json")
fi
[ -n "$want" ] || die "couldn't find a SHA-256 for $asset to check it against; nothing installed"
got=$(sha256 "$tmp/$asset")
[ "$got" = "$want" ] || die "$asset's SHA-256 is $got, not $want as the release says; nothing installed"
step "SHA-256 checked: $got"

# --- Install -----------------------------------------------------------------------------------

install_mac() {
  # A bundle replaced under a running Trek loses its Accessibility and Screen Recording
  # permissions until it restarts (macOS reads them through the file it runs from).
  # shellcheck disable=SC2009 # pgrep matches names, not the whole path of the bundle's binary
  if ps -axo comm= | grep -qxF "$target/Contents/MacOS/trek"; then
    die "Trek is running from $target: quit it first, then run this again"
  fi
  mkdir -p "$dir" || die "couldn't make $dir"
  [ -w "$dir" ] || die "can't write to $dir (choose another with --dir)"
  mkdir "$tmp/app"
  tar -xzf "$tmp/$asset" -C "$tmp/app"
  [ -d "$tmp/app/Trek.app" ] || die "$asset has no Trek.app in it"
  # Staged beside the old one, then swapped in, so a failure leaves the old one whole.
  staged="$dir/.Trek.app.installing"
  rm -rf "$staged"
  ditto --noextattr --norsrc "$tmp/app/Trek.app" "$staged"
  rm -rf "$target"
  mv "$staged" "$target"
  step "installed Trek $version to $target"
  if [ "$dir" != /Applications ] && [ "$dir" != "$HOME/Applications" ]; then
    say "Open it from $target."
  else
    say "Open Trek from Launchpad or Spotlight, or run: open -a Trek"
  fi
}

install_appimage() {
  mkdir -p "$dir" || die "couldn't make $dir"
  [ -w "$dir" ] || die "can't write to $dir (choose another with --dir)"
  chmod 755 "$tmp/$asset"
  # Renamed in over the old one: a running Trek keeps its own copy until it quits.
  mv "$tmp/$asset" "$target.installing"
  mv "$target.installing" "$target"
  printf '%s\n' "$version" > "$target.version"
  step "installed Trek $version to $target (it updates itself)"

  # The app menu entry and its icon, from inside the AppImage (no FUSE needed to extract).
  share=${XDG_DATA_HOME:-$HOME/.local/share}
  if (cd "$tmp" && "$target" --appimage-extract "usr/share/icons/hicolor/256x256/apps/$APP_ID.png" > /dev/null 2>&1) &&
    [ -f "$tmp/squashfs-root/usr/share/icons/hicolor/256x256/apps/$APP_ID.png" ]; then
    mkdir -p "$share/icons/hicolor/256x256/apps"
    cp "$tmp/squashfs-root/usr/share/icons/hicolor/256x256/apps/$APP_ID.png" "$share/icons/hicolor/256x256/apps/"
  fi
  mkdir -p "$share/applications"
  cat > "$share/applications/$APP_ID.desktop" << EOF
[Desktop Entry]
Type=Application
Name=Trek
GenericName=Coding agents
Comment=Every agent, one trail.
Exec=$target %U
Icon=$APP_ID
Terminal=false
Categories=Development;IDE;
Keywords=AI;agent;Claude;Codex;coding;
MimeType=x-scheme-handler/trek;
StartupWMClass=$APP_ID
StartupNotify=true
EOF
  step "added Trek to the app menu ($share/applications/$APP_ID.desktop)"
  if have update-desktop-database; then update-desktop-database "$share/applications" > /dev/null 2>&1 || true; fi

  case ":$PATH:" in
    *":$dir:"*) say "Run: trek" ;;
    *) say "Run: $target   ($dir isn't on your PATH)" ;;
  esac
  say "Trek needs GTK 3, WebKitGTK 4.1 and git (Ubuntu: sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0 git)."
}

install_deb() {
  have apt-get || die "--deb needs apt-get (Debian, Ubuntu and their kin); without it, leave --deb off for the AppImage"
  chmod 644 "$tmp/$asset"
  # apt reads the file as its own unprivileged user, which can't always enter a private temp folder.
  chmod 755 "$tmp"
  # Fresh package lists first: the .deb's dependencies (GTK, WebKitGTK, git) come from them.
  if [ "$(id -u)" = 0 ]; then
    apt-get update -qq && apt-get install -y "$tmp/$asset"
  else
    have sudo || die "--deb needs root or sudo"
    step "installing the .deb with sudo apt-get"
    sudo apt-get update -qq && sudo apt-get install -y "$tmp/$asset"
  fi
  step "installed Trek $version with apt (Trek says when a new version is out; install the new .deb to update)"
  say "Run: trek"
}

case $os in
  Darwin) install_mac ;;
  Linux) if [ "$deb" = 1 ]; then install_deb; else install_appimage; fi ;;
esac
