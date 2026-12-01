# Install Trek on Windows from PowerShell.
#
#   irm https://trekdesktop.com/install.ps1 | iex
#
# It downloads the installer (Trek-Setup-x86_64.exe) from the latest GitHub release
# (github.com/dokyit/Trek), checks its SHA-256 against the release's SHA256SUMS (or, for a release
# from before those, the digest GitHub keeps for each download), and runs it silently for the
# current user: Trek goes to %LOCALAPPDATA%\Programs\Trek, with a Start menu entry. No
# administrator rights. Running it again does nothing when that version is installed already.
#
# Options, as environment variables before the line above, or as parameters when run as a file
# (.\install.ps1 -DryRun) or as a script block:
#   & ([scriptblock]::Create((irm https://trekdesktop.com/install.ps1))) -DryRun
#   -Version <x.y.z>   a release other than the latest               $env:TREK_VERSION
#   -Dir <folder>      where to install                               $env:TREK_INSTALL_DIR
#   -DryRun            say what it would do, change nothing           $env:TREK_DRY_RUN = 1
#   -Force             reinstall even when that version is installed
[CmdletBinding()]
param(
    [string]$Version = $env:TREK_VERSION,
    [string]$Dir = $env:TREK_INSTALL_DIR,
    [switch]$DryRun,
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue' # Invoke-WebRequest's progress bar slows it many times over
Set-StrictMode -Version 2

$Repo = 'dokyit/Trek'
$RepoUrl = "https://github.com/$Repo"
$Asset = 'Trek-Setup-x86_64.exe'
if (-not $DryRun -and $env:TREK_DRY_RUN -in @('1', 'true', 'yes')) { $DryRun = $true }

function Step([string]$Text) { Write-Host "- $Text" }
function Fail([string]$Text) { throw "install.ps1: $Text" }

if ([Environment]::OSVersion.Platform -ne 'Win32NT') {
    Fail 'this is for Windows; on macOS or Linux run: curl -fsSL https://trekdesktop.com/install.sh | sh'
}
if (-not [Environment]::Is64BitOperatingSystem) { Fail 'Trek needs 64-bit Windows' }
if (-not $Dir) { $Dir = Join-Path $env:LOCALAPPDATA 'Programs\Trek' }
# PowerShell 5.1 on older Windows may not offer TLS 1.2 by default, which GitHub requires.
try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch { }

if (-not $Version) {
    # The latest release's address names its tag (v0.4.74); no API call, so no rate limit.
    try {
        $request = [Net.WebRequest]::Create("$RepoUrl/releases/latest")
        $request.AllowAutoRedirect = $false
        $request.UserAgent = 'trek-install'
        $response = $request.GetResponse()
        $location = $response.Headers['Location']
        $response.Close()
    } catch {
        Fail "couldn't reach GitHub to find the latest release: $($_.Exception.Message)"
    }
    if (-not $location -or $location -notmatch '/tag/v?([^/]+)$') { Fail "couldn't tell the latest release from '$location'" }
    $Version = $Matches[1]
}
$Version = $Version.TrimStart('v')
$Tag = "v$Version"
$Base = "$RepoUrl/releases/download/$Tag"
$Exe = Join-Path $Dir 'trek.exe'

Write-Host "Trek $Version for Windows x86_64"
$arch = $env:PROCESSOR_ARCHITECTURE
if ($env:PROCESSOR_ARCHITEW6432) { $arch = $env:PROCESSOR_ARCHITEW6432 }
if ($arch -eq 'ARM64') { Step 'this is an Arm PC: Trek runs as an x64 app, through Windows'' emulation' }

$now = $null
if (Test-Path $Exe) {
    $now = (Get-Item $Exe).VersionInfo.ProductVersion
    if ($now) { $now = ($now -split '[ +]')[0] }
}
if ($now -eq $Version -and -not $Force) {
    Step "Trek $Version is installed already at $Dir`: nothing to do (-Force reinstalls)"
    return
}
if ($now) { Step "replaces Trek $now at $Dir" }

if ($DryRun) {
    Step "would download $Base/$Asset"
    Step "would check its SHA-256 against $Base/SHA256SUMS"
    Step "would run it silently, installing for this user to $Dir"
    Write-Host 'Dry run: nothing changed.'
    return
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("trek-install-" + [Guid]::NewGuid().ToString('n'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    $file = Join-Path $tmp $Asset
    Step "downloading $Asset"
    try {
        Invoke-WebRequest -UseBasicParsing -Uri "$Base/$Asset" -OutFile $file
    } catch {
        Fail "couldn't download $Base/$Asset (is $Version a Trek release?): $($_.Exception.Message)"
    }

    # The release's SHA256SUMS, or, for a release from before those, GitHub's own digest of the file.
    $want = $null
    try {
        $sums = (Invoke-WebRequest -UseBasicParsing -Uri "$Base/SHA256SUMS").Content
        if ($sums -is [byte[]]) { $sums = [Text.Encoding]::UTF8.GetString($sums) }
        foreach ($line in $sums -split "`n") {
            $parts = $line.Trim() -split '\s+', 2
            if ($parts.Count -eq 2 -and $parts[1].TrimStart('*') -eq $Asset) { $want = $parts[0].ToLowerInvariant(); break }
        }
    } catch { }
    if (-not $want) {
        try {
            $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/tags/$Tag" -Headers @{ 'User-Agent' = 'trek-install' }
            $digest = ($release.assets | Where-Object { $_.name -eq $Asset } | Select-Object -First 1).digest
            if ($digest -match '^sha256:([0-9a-f]+)$') { $want = $Matches[1] }
        } catch { }
    }
    if (-not $want) { Fail "couldn't find a SHA-256 for $Asset to check it against; nothing installed" }
    $got = (Get-FileHash -Algorithm SHA256 -Path $file).Hash.ToLowerInvariant()
    if ($got -ne $want) { Fail "$Asset's SHA-256 is $got, not $want as the release says; nothing installed" }
    Step "SHA-256 checked: $got"

    if (Get-Process -Name trek -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -ieq $Exe) }) {
        Fail "Trek is running from $Dir`: quit it first, then run this again"
    }

    # Inno Setup, for this user only (PrivilegesRequired=lowest in script/installer.iss).
    $arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/CURRENTUSER', "/DIR=`"$Dir`"")
    Step 'running the installer'
    # Not Start-Process -Wait: that waits for every process the installer starts, Trek included.
    $process = Start-Process -FilePath $file -ArgumentList $arguments -PassThru
    $null = $process.Handle # keeps the exit code readable once it ends
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { Fail "the installer stopped with exit code $($process.ExitCode); nothing more was changed" }
    if (-not (Test-Path $Exe)) { Fail "the installer finished but there's no $Exe" }
    Step "installed Trek $Version to $Dir"
    Write-Host 'Open Trek from the Start menu, or run:'
    Write-Host "  & `"$Exe`""
} finally {
    Remove-Item -Recurse -Force -LiteralPath $tmp -ErrorAction SilentlyContinue
}
