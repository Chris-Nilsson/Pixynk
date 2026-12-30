# Startar appen, kontrollerar att fönstret öppnas och listar de
# nätverksanslutningar som appen och dess WebView2-processer gör.
param(
    [Parameter(Mandatory)] [string] $App,
    [int] $Sekunder = 40
)
$ErrorActionPreference = 'Stop'

function Get-Processtrad([int] $Rot) {
    $alla = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
    $trad = @($Rot)
    do {
        $antal = $trad.Count
        $trad += @($alla | Where-Object {
            $_.ParentProcessId -in $trad -and $_.ProcessId -notin $trad
        } | ForEach-Object { [int] $_.ProcessId })
    } while ($trad.Count -gt $antal)
    $trad
}

$process = Start-Process -FilePath $App -PassThru
$titel = ''
$webview = 0
$anslutningar = @{}
$slut = (Get-Date).AddSeconds($Sekunder)
while ((Get-Date) -lt $slut) {
    $process.Refresh()
    if ($process.HasExited) { throw "Appen avslutades med kod $($process.ExitCode)" }
    if ($process.MainWindowTitle) { $titel = $process.MainWindowTitle }
    $trad = Get-Processtrad $process.Id
    $webview = [Math]::Max($webview, $trad.Count - 1)
    Get-NetTCPConnection -ErrorAction SilentlyContinue |
        Where-Object {
            $_.OwningProcess -in $trad -and
            $_.RemoteAddress -notin '127.0.0.1', '::1', '0.0.0.0', '::'
        } |
        ForEach-Object {
            $namn = (Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue).Name
            $anslutningar["$namn -> $($_.RemoteAddress):$($_.RemotePort)"] = $true
        }
    Start-Sleep -Milliseconds 250
}
Get-Processtrad $process.Id | ForEach-Object {
    Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue
}

Write-Host "Fönstrets titel: '$titel'"
Write-Host "WebView2-processer: $webview"
Write-Host "Anslutningar till andra datorer: $($anslutningar.Count)"
$anslutningar.Keys | Sort-Object | ForEach-Object { Write-Host "  $_" }

if ($titel -notmatch '^Pixynk \d+\.\d+\.\d+$') { throw 'Fönstret öppnades inte' }
if ($webview -eq 0) { throw 'WebView2 startade inte' }
if ($anslutningar.Count -gt 0) { throw 'Appen anslöt till en annan dator' }
