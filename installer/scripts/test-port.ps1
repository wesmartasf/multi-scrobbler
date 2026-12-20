# Exits 0 if Windows lets us bind the given TCP port, non-zero otherwise.

param(
    [Parameter(Mandatory = $true)][int]$Port,
    [string]$BindAddress = '127.0.0.1'
)

try {
    $ip = [System.Net.IPAddress]::Parse($BindAddress)
    $listener = New-Object System.Net.Sockets.TcpListener($ip, $Port)
    $listener.Start()
    $listener.Stop()
    exit 0
} catch {
    exit 1
}
