# Stops the Multi-Scrobbler Node server (and by default the tray launcher)
# started from this install folder (and only those), so files can be replaced
# or removed cleanly.

param(
    [Parameter(Mandatory = $true)][string]$InstallDir,
    [switch]$ServerOnly
)

$nodeExe = Join-Path $InstallDir 'node\node.exe'
$launcherExe = Join-Path $InstallDir 'ms-launcher.exe'

if ($ServerOnly) {
    $procs = @(Get-Process -Name 'node' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $nodeExe })
} else {
    $procs = @(Get-Process -Name 'node', 'ms-launcher' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $nodeExe -or $_.Path -eq $launcherExe })
}

if ($procs.Count -gt 0) {
    $procs | Stop-Process -Force -ErrorAction SilentlyContinue
    $procs | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
}
exit 0
