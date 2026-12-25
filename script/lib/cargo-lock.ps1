# Runs one command while holding this PC's build lock: script/cargo-locked on Windows, which has
# neither lockf nor flock, and what the PowerShell scripts start cargo through.
#
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File script\lib\cargo-lock.ps1 cargo build -p trek-app
#
# (By -File from another shell or script, as here: called inside PowerShell, a `--` among the
# arguments would be lost.)
#
# The lock is a file this process holds open and lets nobody else open for writing: Windows closes
# it when the process ends, however it ends. The command, and all it starts, is in a job of this
# process's that ends with it, so no build goes on without its lock. The file says who holds it.
#
# TREK_CARGO_LOCK names another file (each checkout has to use the same one), TREK_CARGO_LOCK_WAIT
# how many seconds to wait for it (60); then it says who holds it and exits 75. A command started
# under the lock already runs at once. TREK_LOCKED_WHAT is what to call the command there.
#
# Runs in Windows PowerShell 5.1, which every PC has, and in PowerShell 7.
$ErrorActionPreference = 'Stop'

Add-Type -Namespace Trek -Name Job -MemberDefinition @'
[DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
public static extern IntPtr CreateJobObject(IntPtr attributes, string name);
[DllImport("kernel32.dll", SetLastError = true)]
public static extern bool SetInformationJobObject(IntPtr job, int kind, byte[] info, int size);
[DllImport("kernel32.dll", SetLastError = true)]
public static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
[DllImport("kernel32.dll")]
public static extern IntPtr GetCurrentProcess();
'@

# Whether what is in the job ends with this process. Off again before it ends by itself: a tool a
# build leaves running (MSVC's mspdbsrv.exe) is another build's too.
function Set-EndsWithThis([IntPtr]$Job, [bool]$On) {
    # JOBOBJECT_EXTENDED_LIMIT_INFORMATION, whose LimitFlags are at 16.
    $info = New-Object byte[] $(if ([IntPtr]::Size -eq 8) { 144 } else { 112 })
    if ($On) { [BitConverter]::GetBytes([uint32]0x2000).CopyTo($info, 16) } # KILL_ON_JOB_CLOSE
    [Trek.Job]::SetInformationJobObject($Job, 9, $info, $info.Length)
}

# An argument as Windows programs read it from their command line (CommandLineToArgvW).
function ConvertTo-Argument([string]$Text) {
    if ($Text -and $Text -notmatch '[\s"]') { return $Text }
    '"' + ($Text -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
}

# The arguments as they came: `$args` has been through PowerShell's own reading of them.
$argv = [Environment]::GetCommandLineArgs()
$at = 0
while ($at -lt $argv.Length -and [IO.Path]::GetFileName($argv[$at]) -ne 'cargo-lock.ps1') { $at++ }
$command = @($argv | Select-Object -Skip ($at + 1))
if (-not $command) {
    [Console]::Error.WriteLine('usage: powershell.exe -NoProfile -ExecutionPolicy Bypass -File cargo-lock.ps1 <command> [arguments]')
    exit 64
}
$what = if ($env:TREK_LOCKED_WHAT) { $env:TREK_LOCKED_WHAT } else { $command -join ' ' }
Remove-Item Env:TREK_LOCKED_WHAT -ErrorAction SilentlyContinue

# As script/cargo-locked sets them, for the scripts that start this by itself: a build of theirs in
# the same folder then finds the other's still good.
if (-not $env:CARGO_INCREMENTAL) { $env:CARGO_INCREMENTAL = '0' }
if (-not $env:CI -and -not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = '6' }

$path = $env:TREK_CARGO_LOCK
if (-not $path) { $path = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Temp\trek-cargo.lock' }
$wait = 60.0
if ($env:TREK_CARGO_LOCK_WAIT) { $wait = [double]$env:TREK_CARGO_LOCK_WAIT }

# "<pid>: <its command>" as the lock's holder wrote it.
function Get-Holder {
    try {
        $file = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite')
        try { (New-Object IO.StreamReader $file).ReadToEnd().Trim() } finally { $file.Dispose() }
    } catch { '' }
}

$lock = $null
$waited = [Diagnostics.Stopwatch]::StartNew()
while (-not $lock) {
    try {
        $lock = [IO.File]::Open($path, 'OpenOrCreate', 'ReadWrite', 'Read')
    } catch {
        $why = $_.Exception
        while ($why.InnerException) { $why = $why.InnerException }
        # ERROR_SHARING_VIOLATION: somebody has it. Anything else would never come free.
        if ($why.HResult -ne -2147024864) {
            [Console]::Error.WriteLine("cargo-locked: can't open the build lock ${path}: $($why.Message)")
            exit 1
        }
        $holder = Get-Holder
        if ($env:TREK_CARGO_LOCK_HOLDER -and $holder.StartsWith("$($env:TREK_CARGO_LOCK_HOLDER): ")) { break }
        if ($waited.Elapsed.TotalSeconds -ge $wait) {
            $who = if ($holder) { " ($holder)" } else { '' }
            [Console]::Error.WriteLine("cargo-locked: another build held the lock for $wait s$who; run this again")
            exit 75
        }
        Start-Sleep -Milliseconds 200
    }
}

$job = [IntPtr]::Zero
if ($lock) {
    $name = [Text.Encoding]::UTF8.GetBytes("${PID}: $what")
    $lock.SetLength(0)
    $lock.Write($name, 0, $name.Length)
    $lock.Flush()
    $env:TREK_CARGO_LOCK_HOLDER = "$PID"
    $job = [Trek.Job]::CreateJobObject([IntPtr]::Zero, $null)
    if (-not (Set-EndsWithThis $job $true) -or
        -not [Trek.Job]::AssignProcessToJobObject($job, [Trek.Job]::GetCurrentProcess())) {
        [Console]::Error.WriteLine("cargo-locked: this build goes on if it loses its lock (no job: $([Runtime.InteropServices.Marshal]::GetLastWin32Error()))")
        $job = [IntPtr]::Zero
    }
}

$start = New-Object Diagnostics.ProcessStartInfo
$start.FileName = $command[0]
$start.Arguments = @($command | Select-Object -Skip 1 | ForEach-Object { ConvertTo-Argument $_ }) -join ' '
$start.UseShellExecute = $false # its input and output are this process's own
$start.WorkingDirectory = (Get-Location -PSProvider FileSystem).ProviderPath
$status = 1
try {
    $running = [Diagnostics.Process]::Start($start)
    $running.WaitForExit()
    $status = $running.ExitCode
} catch {
    [Console]::Error.WriteLine("cargo-locked: $($command[0]) didn't start: $($_.Exception.Message)")
}
if ($job -ne [IntPtr]::Zero) { [void](Set-EndsWithThis $job $false) }
if ($lock) { $lock.Dispose() }
exit $status
