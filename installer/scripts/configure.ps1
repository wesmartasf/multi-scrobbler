# Writes or updates PORT in %LOCALAPPDATA%\MultiScrobbler\.env while preserving
# any other settings the user has added, and ensures the logs folder exists.

param(
    [Parameter(Mandatory = $true)][int]$Port,
    [Parameter(Mandatory = $true)][string]$DataDir
)

New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $DataDir 'logs') | Out-Null

$envFile = Join-Path $DataDir '.env'
if (Test-Path $envFile) {
    $lines = @(Get-Content -Path $envFile)
    $found = $false
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match '^\s*PORT\s*=') {
            $lines[$i] = "PORT=$Port"
            $found = $true
        }
    }
    if (-not $found) {
        $lines += "PORT=$Port"
    }
    Set-Content -Path $envFile -Value $lines -Encoding UTF8
} else {
    @(
        '# Multi-Scrobbler Windows settings'
        "PORT=$Port"
    ) | Set-Content -Path $envFile -Encoding UTF8
}
exit 0
