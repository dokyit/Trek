#Requires -Version 7.0
# Build and publish the Windows half of a Trek release (docs/RELEASING.md). The PowerShell
# counterpart of script/release.sh: the Mac publishes first, this attaches Windows artifacts
# to the release it already made.
#
#   pwsh script/release.ps1 <version> [-Channel stable|beta|nightly] [-Notes FILE] [-Publish]
#   pwsh script/release.ps1 <version> [-Channel C] -BuildOnly [-SkipTests]
#   pwsh script/release.ps1 <version> [-Channel C] -PublishOnly [-Publish] [-ExistingManifest FILE]
#
# Sets the workspace version for the build, builds trek.exe and trek-mcp.exe (release,
# --locked), smokes trek-core, packs Trek-<version>-windows-x86_64.zip flat, signs it with
# minisign (trusted comment "Trek <version> windows-x86_64 built=<seconds>"), builds the Inno installer, keeps
# the executables' .pdb files in Trek-<version>-windows-x86_64.pdb.zip (their symbols, which the
# release doesn't ship; docs/RELEASING.md, "Symbols") and writes the channel manifest to
# dist/release/<version>/. With -Publish it uploads to the channel's EXISTING GitHub release -
# zip, .minisig, installer and symbols first, the merged <channel>.json last,
# --clobber - like release.sh does. It never creates a release, tag or commit, and always puts
# Cargo.toml and Cargo.lock back; without -Publish nothing leaves the machine.
#
# The halves also run separately, so the release workflow can build the zip while the Mac is
# still working: -BuildOnly stops once the zip, installer, signature and notes are in
# dist/release/<version>/, and -PublishOnly takes that directory, merges windows-x86_64 into
# the release's <channel>.json and, with -Publish, uploads.
#
# Environment (same names as release.sh):
#   TREK_MINISIGN_KEY          secret key (default ~/.trek-signing/minisign.key); a locked one
#                              takes TREK_MINISIGN_PASSWORD on stdin
#   TREK_MINISIGN_PASSWORD     the key's password (the workflow feeds it from secrets)
#   TREK_RELEASE_REPO          GitHub repository (default dokyit/Trek)
#   TREK_RELEASE_DOWNLOAD_URL  where the manifest says the archive lives (default: the GitHub
#                              release); for testing against a local server
#   BUILD=0                    reuse the binaries already in the release target dir - for
#                              exercising this script, never for a real build (-Publish refuses)
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Version,

    [ValidateSet('stable', 'beta', 'nightly')]
    [string]$Channel = 'stable',

    # Release notes file (release.yml checks it: script/lib/notes.sh). Without one, a line, never the
    # git log: nightly's, or that none were given (release.sh's rule). Only used when there is no
    # existing manifest to merge into.
    [string]$Notes,

    # Minisign secret key (default $env:TREK_MINISIGN_KEY, else ~/.trek-signing/minisign.key)
    [string]$Key,

    # Public key the signature is verified against (default assets/update/minisign.pub).
    # -Publish insists on the shipped key: a release users can't verify is worse than none.
    [string]$PubKey,

    # The minisign binary (default: "minisign" on PATH; the workflow passes the downloaded one).
    [string]$Minisign = 'minisign',

    # An existing <channel>.json to merge into, instead of a fresh manifest - dry runs only;
    # -Publish always downloads the release's own.
    [string]$ExistingManifest,

    # Upload the zip, signature and merged manifest to the release that must already exist.
    [switch]$Publish,

    # Stop after the build, zip, installer, signature and notes: the manifest merge and upload
    # need the Mac's release, so they're the -PublishOnly half (the release workflow's publish
    # job) while this half runs in parallel with it.
    [switch]$BuildOnly,

    # Only the publish half: dist/release/<version>/ must already hold the build half's zip
    # (and its .minisig and installer, if it made them).
    [switch]$PublishOnly,

    # Skip the `cargo test -p trek-core --locked` smoke (still runs by default, like the
    # workflow).
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
. (Join-Path $PSScriptRoot 'lib\release-manifest.ps1')

function Say([string]$Msg) { Write-Host $Msg }
function Die([string]$Msg) { [Console]::Error.WriteLine("release: $Msg"); exit 1 }

function Invoke-TrekReleasePublish {
    # The shared publish tail: take the manifest to merge into (-Publish downloads the release's
    # own; a dry run gets -ExistingManifest), merge the windows-x86_64 entry in and write
    # <channel>.json into $Out. With -Publish it then uploads zip, signature, installer and
    # manifest and drops stale archives; without it, it only says what would be uploaded.
    # Reads what the build half produced through $sha, $signature, $haveInstaller, $installerPath.
    $base = if ($env:TREK_RELEASE_DOWNLOAD_URL) { $env:TREK_RELEASE_DOWNLOAD_URL } else { "https://github.com/$Repo/releases/download/$ReleaseTag" }
    $url = "$($base.TrimEnd('/'))/$Name"
    $manifestPath = Join-Path $Out "$Channel.json"
    $existing = $null
    if ($Publish) {
        $dl = Join-Path ([IO.Path]::GetTempPath()) "trek-manifest-$PID"
        New-Item -ItemType Directory -Force $dl | Out-Null
        & gh release download $ReleaseTag --repo $Repo -p "$Channel.json" -D $dl --clobber
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path (Join-Path $dl "$Channel.json"))) {
            Die "no $Channel.json on release $ReleaseTag - the Mac's release.sh publishes it first"
        }
        $existing = Get-Content (Join-Path $dl "$Channel.json") -Raw | ConvertFrom-Json
        Remove-Item $dl -Recurse -Force -ErrorAction SilentlyContinue
    } elseif ($ExistingManifest) {
        if (-not (Test-Path $ExistingManifest)) { Die "no manifest at $ExistingManifest" }
        $existing = Get-Content $ExistingManifest -Raw | ConvertFrom-Json
    }
    # Notes fill a fresh manifest only; an existing one keeps the Mac's. The build half leaves
    # notes.md in $Out.
    $notesText = ''
    if (Test-Path "$Out\notes.md") { $notesText = (Get-Content "$Out\notes.md" -Raw).Trim() }
    $merged = Merge-TrekReleaseManifest -Manifest $existing -Version $Version -Platform $Platform `
        -Url $url -Sha256 $sha -Signature $signature -Notes $notesText
    if ($existing -and -not ($merged.platforms.PSObject.Properties.Name | Where-Object { $_ -like 'darwin-*' })) {
        # The Mac publishes first, always; a manifest without its entry is the wrong release or a
        # half-published one, and attaching Windows to it would ship an update only Windows sees.
        $msg = 'the existing manifest has no darwin-* entry - is this the right release, did the Mac publish?'
        if ($Publish) { Die $msg } else { Say " ! $msg" }
    }
    [IO.File]::WriteAllText($manifestPath, ($merged | ConvertTo-Json -Depth 8) + "`n")
    Say " $manifestPath -> $url"

    $haveSymbols = Test-Path "$Out\$SymbolsName"
    # Missing symbols don't hold the update back; release.yml's last job says they're missing.
    if (-not $haveSymbols) { Say " ! no $($SymbolsName): this build's frames can't be named later" }
    $assets = @("$Out\$Name") + $(if ($signature) { @("$Out\$Name.minisig") } else { @() }) + $(if ($haveInstaller) { @($installerPath) } else { @() }) + $(if ($haveSymbols) { @("$Out\$SymbolsName") } else { @() }) + @($manifestPath)
    if (-not $Publish) {
        Say " dry run: $Out ready; not publishing. Would upload to ${Repo}'s release $ReleaseTag ($Channel):"
        foreach ($a in $assets) { Say "   $(Split-Path $a -Leaf)" }
        exit 0
    }

    # ---------- publish ----------
    # Archive and signature first, the manifest that points at them last (release.sh's order):
    # a client that fetches the manifest mid-upload finds the zip already there.
    $uploadFiles = @("$Out\$Name")
    if ($signature) { $uploadFiles += "$Out\$Name.minisig" }
    if ($haveInstaller) { $uploadFiles += $installerPath }
    # The symbols go with the build they name, never after it.
    if ($haveSymbols) { $uploadFiles += "$Out\$SymbolsName" }
    & gh release upload $ReleaseTag --repo $Repo --clobber @uploadFiles
    if ($LASTEXITCODE -ne 0) { Die 'uploading the archive failed' }
    & gh release upload $ReleaseTag --repo $Repo --clobber $manifestPath
    if ($LASTEXITCODE -ne 0) { Die 'uploading the manifest failed - the release still has the previous one' }
    # Stale Windows archives under the moving beta/nightly tags get removed, like release.sh
    # does for the Mac's.
    $assetNames = & gh release view $ReleaseTag --repo $Repo --json assets --jq '.assets[].name'
    foreach ($asset in $assetNames) {
        if (($asset -like "Trek-*-$Platform.zip*" -or $asset -like "Trek-*-$Platform.pdb.zip") -and
            $asset -ne $Name -and $asset -ne "$Name.minisig" -and $asset -ne $SymbolsName) {
            & gh release delete-asset $ReleaseTag $asset --repo $Repo -y
        }
    }
    Say " published Trek $Version for $Platform on $Channel`: https://github.com/$Repo/releases/tag/$ReleaseTag"
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    [Console]::Error.WriteLine('usage: pwsh script/release.ps1 <version> [-Channel stable|beta|nightly] [-Notes FILE] [-Publish]')
    exit 2
}
$Version = $Version.TrimStart('v')
if ($Version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$') { Die "$Version is not a semver version" }
$pre = if ($Version.Contains('-')) { $Version.Substring($Version.IndexOf('-') + 1) } else { '' }
$channelBad = switch ($Channel) {
    'stable'   { [bool]$pre }
    { $_ -in 'beta', 'nightly' } { -not $pre.StartsWith($_) }
}
if ($channelBad) {
    $msg = if ($Channel -eq 'stable') { "stable versions have no pre-release suffix ($Version)" } else { "$Channel versions look like 1.2.3-$Channel.N ($Version)" }
    # A dry run may build any version (script/release.ps1 0.0.0-test); publishing may not.
    if ($Publish) { Die $msg } else { Say " ! $msg - allowed only because this is a dry run" }
}
if ($Notes -and -not (Test-Path $Notes)) { Die "no notes file at $Notes" }
if ($Publish -and $env:BUILD -eq '0') { Die 'BUILD=0 only exercises a dry run; -Publish builds for real' }
if ($Publish -and $PubKey) { Die '-Publish verifies against assets/update/minisign.pub, not a test key' }
if ($Publish -and $ExistingManifest) { Die '-Publish downloads the release''s own manifest; -ExistingManifest is for dry runs' }
if ($BuildOnly -and $PublishOnly) { Die 'choose -BuildOnly or -PublishOnly, not both' }
if ($BuildOnly -and $Publish) { Die '-BuildOnly never uploads; the upload half is -PublishOnly -Publish' }
if ($BuildOnly -and $ExistingManifest) { Die '-ExistingManifest feeds the manifest merge, which is the -PublishOnly half' }
if ($PublishOnly -and $SkipTests) { Say ' ! -SkipTests does nothing with -PublishOnly: no build, no tests' }
if (-not $PubKey) { $PubKey = 'assets\update\minisign.pub' }

$Repo = if ($env:TREK_RELEASE_REPO) { $env:TREK_RELEASE_REPO } else { 'dokyit/Trek' }
$Platform = 'windows-x86_64'
$Name = "Trek-$Version-$Platform.zip"
# Not "...-windows-x86_64.zip": the site and the clean-ups below find the archive by that ending.
$SymbolsName = "Trek-$Version-$Platform.pdb.zip"
$ReleaseTag = if ($Channel -eq 'stable') { "v$Version" } else { $Channel }
$Out = "dist\release\$Version"
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
$BinDir = Join-Path $TargetDir 'release'

# ---------- checks ----------
if ($PublishOnly) {
    # The build half's output is this half's input: dist\release\<version>\ as it left it (the
    # release workflow's publish job downloads it as an artifact). Recompute what it knew.
    if (-not (Test-Path "$Out\$Name")) { Die "no $Out\$Name - the -BuildOnly half runs first" }
    $sha = (Get-FileHash "$Out\$Name" -Algorithm SHA256).Hash.ToLowerInvariant()
    $signature = ''
    if (Test-Path "$Out\$Name.minisig") {
        # minisign.exe writes CRLF; the Mac's manifest has LF, and so should this one.
        $signature = (Get-Content "$Out\$Name.minisig" -Raw).Trim() -replace "`r`n", "`n"
    }
    if ($Publish -and -not $signature) { Die "$Out\$Name.minisig is missing - an unsigned update is refused by every Trek" }
    $installerName = "Trek-Setup-x86_64.exe"
    $installerPath = Join-Path $Out $installerName
    $haveInstaller = Test-Path $installerPath
    if ($Notes) { Copy-Item $Notes "$Out\notes.md" -Force }
    if ($Publish) {
        & gh auth status *> $null
        if ($LASTEXITCODE -ne 0) { Die "gh isn't logged in" }
        & gh release view $ReleaseTag --repo $Repo *> $null
        if ($LASTEXITCODE -ne 0) { Die "release $ReleaseTag doesn't exist - the Mac's script/release.sh publishes first" }
    }
    Invoke-TrekReleasePublish
    exit 0
}

if (-not $Key) { $Key = $env:TREK_MINISIGN_KEY }
if (-not $Key) {
    $default = Join-Path $HOME '.trek-signing\minisign.key'
    if (Test-Path $default) { $Key = $default }
}
$haveKey = $Key -and (Test-Path $Key)
if ($Key -and -not $haveKey) { Die "no minisign secret key at $Key (docs/RELEASING.md)" }
if ($Publish -and -not $haveKey) { Die 'publishing needs a minisign key (TREK_MINISIGN_KEY); an unsigned update is refused by every Trek' }
if ($haveKey) {
    if (Test-Path $Minisign -PathType Leaf) { $Minisign = (Resolve-Path $Minisign).Path }
    elseif (-not (Get-Command $Minisign -ErrorAction SilentlyContinue)) { Die "minisign isn't installed (see docs/RELEASING.md)" }
}

if ($Publish) {
    & gh auth status *> $null
    if ($LASTEXITCODE -ne 0) { Die "gh isn't logged in" }
    & gh release view $ReleaseTag --repo $Repo *> $null
    if ($LASTEXITCODE -ne 0) { Die "release $ReleaseTag doesn't exist - the Mac's script/release.sh publishes first" }
    if (git status --porcelain) { Die 'the working tree has changes; commit or stash them first' }
}

# ---------- version ----------
# Set for the build, put back on the way out - release.ps1 never commits or tags (the Mac's
# release.sh already did for stable).
$backup = Join-Path ([IO.Path]::GetTempPath()) "trek-release-$PID"
New-Item -ItemType Directory -Force $backup | Out-Null
Copy-Item Cargo.toml, Cargo.lock $backup
try {
    $current = $null
    $toml = Get-Content Cargo.toml
    $inPkg = $false
    foreach ($line in $toml) {
        if ($line -match '^\s*\[') { $inPkg = $line -match '^\[workspace\.package\]' }
        elseif ($inPkg -and $line -match '^\s*version\s*=') {
            $current = ($line -replace '^\s*version\s*=\s*"([^"]*)".*$', '$1')
        }
        if ($null -ne $current) { break }
    }
    if (-not $current) { Die 'no [workspace.package] version in Cargo.toml' }
    if ($Version -ne $current) {
        # The Mac's script committed (stable) or tagged (beta, nightly) a tree that already has the
        # version; a runner building a tree that doesn't has the wrong ref and would ship a Trek
        # whose own version disagrees with its manifest. (The release workflow's build job runs
        # -BuildOnly on the run's commit and bumps it here itself, in parallel with the Mac.)
        if ($Publish -and $env:GITHUB_ACTIONS) { Die "the checked-out tree is version $current, not $Version - wrong ref?" }
        Say " version $current -> $Version"
        $inPkg = $false
        $toml = $toml | ForEach-Object {
            if ($_ -match '^\s*\[') { $inPkg = $_ -match '^\[workspace\.package\]' }
            elseif ($inPkg -and $_ -match '^\s*version\s*=') { $_ = "version = `"$Version`"" }
            $_
        }
        [IO.File]::WriteAllText((Resolve-Path Cargo.toml).Path, ($toml -join "`n") + "`n")
        # Workspace versions live in Cargo.lock too; refresh it so --locked builds.
        & cargo update --workspace --offline 2> $null
        if ($LASTEXITCODE -ne 0) {
            & cargo update --workspace
            if ($LASTEXITCODE -ne 0) { Die 'could not update Cargo.lock for the version bump' }
        }
    }

    # ---------- build ----------
    # When the code being released was committed: compiled in, and signed into the trusted comment
    # below, for the updater to order releases by (script/lib/built.sh says the same in sh). Kept
    # when release.yml set it; else the newest commit that isn't a "Release v<version>" bump.
    if (-not $env:TREK_BUILT) {
        $env:TREK_BUILT = (& git log -1 --format=%ct --invert-grep --grep='^Release v[0-9]' HEAD 2> $null)
    }
    if ("$env:TREK_BUILT" -notmatch '^\d+$') { Die "can't tell when HEAD's code was committed (TREK_BUILT='$env:TREK_BUILT')" }
    Say " built from code committed at $env:TREK_BUILT (Unix seconds)"
    $packages = @('trek-app', 'trek-mcp')
    # TODO(wp/updater): add 'trek-update' once the helper crate exists on this base - the
    # updater worker adds it; the zip layout is fixed with it in mind.
    if (Test-Path 'crates\trek-update') { $packages += 'trek-update' }
    if ($env:BUILD -eq '0') {
        Say ' build: BUILD=0, reusing the binaries already in the target dir'
    } else {
        $buildArgs = @('--release', '--locked') + ($packages | ForEach-Object { '-p'; $_ })
        # Unstripped, so the linker writes each executable's symbols to its .pdb (Cargo.toml's
        # [profile.release]; a strip there makes it link with /DEBUG:NONE, and no .pdb). The .exe
        # gains only the .pdb's name. warm-release.yml builds the dependencies the same way, or
        # this build would compile them all again.
        $env:CARGO_PROFILE_RELEASE_STRIP = 'false'
        Say " build: cargo build $($buildArgs -join ' ')"
        & cargo build @buildArgs
        if ($LASTEXITCODE -ne 0) { Die 'cargo build failed' }
    }
    if (-not $SkipTests) {
        Say ' smoke: cargo test -p trek-core --locked'
        & cargo test -p trek-core --locked
        if ($LASTEXITCODE -ne 0) { Die 'trek-core tests failed' }
    }

    # ---------- archive, checksum, signature ----------
    $exes = @('trek.exe', 'trek-mcp.exe')
    # TODO(wp/updater): include trek-update.exe once the crate exists.
    if (Test-Path 'crates\trek-update') { $exes += 'trek-update.exe' }
    $staged = @()
    foreach ($exe in $exes) {
        $p = Join-Path $BinDir $exe
        if (-not (Test-Path $p)) { Die "$p missing after build" }
        # They carry the Visual C++ runtime (script/static_vcruntime.rs), C++ and OpenMP included
        # (whisper.cpp's, vendor/whisper-rs-sys): one that asks for one of its DLLs doesn't start on a
        # Windows without the redistributable.
        if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($p)) -match '(?i)(vcruntime140|msvcp140|vcomp140)') { Die "$exe needs the Visual C++ runtime's $($Matches[1]).dll" }
        $staged += $p
    }
    Remove-Item $Out -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force $Out | Out-Null
    Compress-Archive -Path $staged -DestinationPath "$Out\$Name" -Force
    # The layout is a contract with the updater: flat, exactly these files.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path "$Out\$Name").Path)
    try { $entries = @($zip.Entries | ForEach-Object FullName | Sort-Object) } finally { $zip.Dispose() }
    if (($entries -join '|') -ne (($exes | Sort-Object) -join '|')) {
        Die "$Name holds [$($entries -join ', ')], expected exactly [$($exes -join ', ')]"
    }
    $sha = (Get-FileHash "$Out\$Name" -Algorithm SHA256).Hash.ToLowerInvariant()

    # ---------- symbols ----------
    # Kept beside the release, never in it (docs/RELEASING.md, "Symbols"): each executable's .pdb,
    # which Cargo puts beside it, a dash in the name an underscore.
    $pdbs = @()
    foreach ($exe in $exes) {
        $stem = [IO.Path]::GetFileNameWithoutExtension($exe)
        $pdb = @("$stem.pdb", "$($stem.Replace('-', '_')).pdb") | ForEach-Object { Join-Path $BinDir $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
        if ($pdb) { $pdbs += $pdb } else { Say " ! no .pdb for $exe in $BinDir" }
    }
    if ($pdbs) {
        Compress-Archive -Path $pdbs -DestinationPath "$Out\$SymbolsName" -Force
        Say " $SymbolsName  ($($pdbs.Count) .pdb)"
    }

    # ---------- installer (.exe) ----------
    $iscc = Get-Command "iscc" -ErrorAction SilentlyContinue
    if (-not $iscc) {
        $innoDefault = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
        if (Test-Path $innoDefault) { $iscc = $innoDefault }
    }
    $installerName = "Trek-Setup-x86_64.exe"
    $installerPath = Join-Path $Out $installerName
    $haveInstaller = $false
    if ($iscc) {
        Say " building Windows setup wizard ($installerName)..."
        $issFile = Join-Path $PSScriptRoot "installer.iss"
        if (Test-Path $issFile) {
            $absBin = (Resolve-Path $BinDir).Path
            $absOut = (Resolve-Path $Out).Path
            & $iscc "/DAppVersion=$Version" "/DBinDir=$absBin" "/O$absOut" "/F$($installerName.Replace('.exe', ''))" $issFile
            if ($LASTEXITCODE -eq 0 -and (Test-Path $installerPath)) {
                $haveInstaller = $true
                $installerSha = (Get-FileHash $installerPath -Algorithm SHA256).Hash.ToLowerInvariant()
                Say " $installerName  sha256 $installerSha"
            } else {
                if ($Publish) { Die "Inno Setup compilation failed" } else { Say " ! Inno Setup compilation failed" }
            }
        }
    } else {
        if ($Publish) { Die "iscc not found; cannot build Windows setup installer (.exe)" } else { Say " ! iscc not found; skipping Windows setup installer (.exe)" }
    }

    $signature = ''
    if ($haveKey) {
        # Whether the key has a password: minisign's key names its KDF ("Sc", scrypt) or none.
        $keyLines = Get-Content $Key
        $keyLocked = $false
        try { $keyLocked = [Text.Encoding]::ASCII.GetString([Convert]::FromBase64String($keyLines[1])[2..3]) -eq 'Sc' } catch {}
        if (-not $keyLocked) {
            Say " ! $Key has no password: anything running as you can read it and sign updates"
            Say '   every installed Trek accepts. Give it one: docs/RELEASING.md, "Update signing key".'
        }
        $signArgs = @('-S', '-s', $Key, '-m', "$Out\$Name", '-x', "$Out\$Name.minisig", '-t', "Trek $Version $Platform built=$env:TREK_BUILT")
        if ($keyLocked -and $env:TREK_MINISIGN_PASSWORD) {
            $env:TREK_MINISIGN_PASSWORD | & $Minisign @signArgs | Out-Null
        } else {
            # No password known: minisign asks on stdin itself (dry run with an unlocked key
            # reads nothing at all).
            & $Minisign @signArgs | Out-Null
        }
        if ($LASTEXITCODE -ne 0) { Die 'minisign signing failed' }
        & $Minisign -V -q -p $PubKey -m "$Out\$Name" -x "$Out\$Name.minisig"
        if ($LASTEXITCODE -ne 0) { Die "$Key doesn't match $PubKey; Trek would refuse this release" }
        # minisign.exe writes CRLF; the Mac's manifest has LF, and so should this one.
        $signature = (Get-Content "$Out\$Name.minisig" -Raw).Trim() -replace "`r`n", "`n"
        Say " $Name  sha256 $sha  (signature verified with $PubKey)"
    } else {
        Say " ! no minisign key - $Name is left unsigned; Trek would refuse this update"
    }

    # ---------- notes ----------
    if ($Notes) {
        Copy-Item $Notes "$Out\notes.md"
    } else {
        # The notes are for the people who use Trek, so never the commit log: the same lines as
        # script/lib/notes.sh's TREK_NIGHTLY_NOTE and TREK_NO_NOTES.
        $text = "- No release notes were given.`n"
        if ($Channel -eq 'nightly') { $text = "- The newest changes to Trek, built nightly before they reach Beta.`n" }
        [IO.File]::WriteAllText((Join-Path $Out 'notes.md'), $text)
    }

    if ($BuildOnly) {
        # The manifest merge needs the release the Mac is still publishing, so it waits for the
        # -PublishOnly half; the workflow carries $Out there as an artifact.
        Say " build half done: $Out"
        foreach ($a in Get-ChildItem $Out) { Say "   $($a.Name)" }
        exit 0
    }
    Invoke-TrekReleasePublish
} finally {
    Remove-Item Env:CARGO_PROFILE_RELEASE_STRIP -ErrorAction SilentlyContinue
    Copy-Item "$backup\Cargo.toml", "$backup\Cargo.lock" . -Force
    Remove-Item $backup -Recurse -Force -ErrorAction SilentlyContinue
}
