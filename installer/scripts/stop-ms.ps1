# Stops the Multi-Scrobbler Node server, optional windows-scrobbler.py helper,
# (and by default the tray launcher) started from this install folder, so files
# can be replaced or removed cleanly without affecting other processes.

param(
    [Parameter(Mandatory = $true)][string]$InstallDir,
    [switch]$ServerOnly
)

$entryPoint = Join-Path $InstallDir 'app\src\backend\index.ts'
$pyHelper = Join-Path $InstallDir 'data\windows-scrobbler.py'
$launcherExe = Join-Path $InstallDir 'ms-launcher.exe'

$nodeProcs = @(Get-CimInstance Win32_Process -Filter "Name = 'node.exe'" -ErrorAction SilentlyContinue |
    Where-Object { $_.CommandLine -and $_.CommandLine.Contains($entryPoint) })

foreach ($p in $nodeProcs) {
    Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue
}

$pyProcs = @(Get-CimInstance Win32_Process -Filter "Name = 'python.exe' OR Name = 'pythonw.exe'" -ErrorAction SilentlyContinue |
    Where-Object { $_.CommandLine -and $_.CommandLine.Contains($pyHelper) })

foreach ($p in $pyProcs) {
    Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue
}

if (-not $ServerOnly) {
    $launchers = @(Get-Process -Name 'ms-launcher' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $launcherExe })
    if ($launchers.Count -gt 0) {
        $launchers | Stop-Process -Force -ErrorAction SilentlyContinue
        $launchers | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
    }
}
exit 0
