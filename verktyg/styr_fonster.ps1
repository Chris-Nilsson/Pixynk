# Styr fönstret i appen. Läses in av prova_fonstret.ps1 och
# prova_kopiera.ps1.
$port = 9333

# Läser ett skript som är en funktion, utan kommentarerna överst.
function Get-Skript([string] $Fil) {
    ((Get-Content -Raw -Encoding utf8 $Fil) -replace '(?m)^//.*$', '').Trim().TrimEnd(';')
}

# Låter skriptet styra fönstret. Inställningen finns bara på GitHubs dator, som
# kastas efter bygget, och aldrig i appen. GitHub kör som administratör, och då
# gäller varken miljövariabeln eller inställningar för användaren.
function Enable-Styrning([string] $App) {
    $princip = 'HKLM:\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
    if (-not (Test-Path $princip)) { New-Item -Force $princip | Out-Null }
    Set-ItemProperty $princip -Name (Split-Path -Leaf $App) -Value "--remote-debugging-port=$port"
}

# Startar appen, kör JavaScript i fönstret, stänger appen och ger svaret.
function Invoke-Fonster([string] $App, [string] $Uttryck) {
    $process = Start-Process -FilePath $App -PassThru
    try {
        $sida = $null
        for ($i = 0; $i -lt 60 -and -not $sida; $i++) {
            Start-Sleep -Milliseconds 500
            try {
                $sida = Invoke-RestMethod "http://127.0.0.1:$port/json" |
                    ForEach-Object { $_ } | Where-Object url -Like 'http://tauri.localhost*' | Select-Object -First 1
            } catch { }
        }
        if (-not $sida) {
            Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
                Select-Object -First 1 | ForEach-Object { Write-Host $_.CommandLine }
            throw 'Fönstret gick inte att styra'
        }
        $klocka = [Threading.CancellationTokenSource]::new(180000)
        $avbryt = $klocka.Token
        $kanal = [Net.WebSockets.ClientWebSocket]::new()
        $kanal.ConnectAsync([uri] $sida.webSocketDebuggerUrl, $avbryt).GetAwaiter().GetResult() | Out-Null
        $fraga = @{
            id = 1; method = 'Runtime.evaluate'
            params = @{ expression = $Uttryck; awaitPromise = $true; returnByValue = $true }
        } | ConvertTo-Json -Depth 5 -Compress
        $byte = [Text.Encoding]::UTF8.GetBytes($fraga)
        $kanal.SendAsync([ArraySegment[byte]]::new($byte), [Net.WebSockets.WebSocketMessageType]::Text, $true, $avbryt).GetAwaiter().GetResult() | Out-Null
        $buffert = [byte[]]::new(65536)
        $minne = [IO.MemoryStream]::new()
        do {
            $del = $kanal.ReceiveAsync([ArraySegment[byte]]::new($buffert), $avbryt).GetAwaiter().GetResult()
            $minne.Write($buffert, 0, $del.Count)
        } until ($del.EndOfMessage)
        $svar = [Text.Encoding]::UTF8.GetString($minne.ToArray()) | ConvertFrom-Json
        if (-not $svar.result -or $svar.result.exceptionDetails) {
            throw "Provet i fönstret misslyckades: $($svar | ConvertTo-Json -Depth 10)"
        }
        $svar.result.result.value
    } finally {
        # Stäng som en användare gör, så att WebView2 också avslutas.
        $process.CloseMainWindow() | Out-Null
        if (-not $process.WaitForExit(10000)) { Stop-Process -Id $process.Id -Force }
        Start-Sleep -Seconds 2
    }
}
