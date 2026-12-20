# Stops the Multi-Scrobbler Node server (and by default the tray launcher)
# started from this install folder (and only those), so files can be replaced
# or removed cleanly without affecting other Node.js processes.

param(
    [Parameter(Mandatory = $true)][string]$InstallDir,
    [switch]$ServerOnly
)

$entryPoint = Join-Path $InstallDir 'app\src\backend\index.ts'
$launcherExe = Join-Path $InstallDir 'ms-launcher.exe'

$nodeProcs = @(Get-CimInstance Win32_Process -Filter "Name = 'node.exe'" -ErrorAction SilentlyContinue |
    Where-Object { $_.CommandLine -and $_.CommandLine.Contains($entryPoint) })

foreach ($p in $nodeProcs) {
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
