# Provar hela vägen från jämförelse till kopiering i det riktiga fönstret, med
# påhittade filer på två diskar. Windows loggar alla anslutningar under tiden,
# och appen och rclone får inte göra någon.
param([Parameter(Mandatory)] [string] $App)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Körs bara på GitHubs tillfälliga dator' }
. "$PSScriptRoot\styr_fonster.ps1"

# F: är en egen liten disk i en fil.
if (Test-Path 'F:\') { throw 'F: används redan' }
$disk = Join-Path $env:RUNNER_TEMP 'mal.vhdx'
@"
create vdisk file="$disk" maximum=4096 type=expandable
select vdisk file="$disk"
attach vdisk
create partition primary
format fs=ntfs quick
assign letter=F
"@ | diskpart | Out-Host
if (-not (Test-Path 'F:\')) { throw 'F: kunde inte skapas' }

$kalla = 'C:\Prov\Källa'
$mal = 'F:\Mål'
$tid = [datetime]::new(2010, 2, 6, 12, 0, 0, [DateTimeKind]::Utc)
function Ny-Fil([string] $Namn, [string] $Text, [datetime] $Andrad = $tid) {
    $fil = New-Item -Force -ItemType File -Path $Namn -Value $Text
    $fil.LastWriteTimeUtc = $Andrad
}
Ny-Fil "$kalla\Öland\ny å.jpg" 'bara i källan'
New-Item -Force -ItemType Directory "$kalla\Familj\Höst" | Out-Null
Ny-Fil "$kalla\olika.jpg" 'i källan'
Ny-Fil "$kalla\inte vald.jpg" 'ska inte kopieras'
Ny-Fil "$kalla\ändras.jpg" 'före jämförelsen'
Ny-Fil "$mal\olika.jpg" 'i målet' $tid.AddYears(15)
Ny-Fil "$mal\2010\bara.jpg" 'bara i målet'
Ny-Fil "$mal\inte heller.jpg" 'ska inte heller kopieras'
# Så stora att det syns i fönstret att de kopieras och verifieras. Den som
# bara finns i målet kopieras sist, och då är de andra redan klara.
foreach ($fil in @{ "$kalla\Öland\ny å.jpg" = 400MB; "$mal\2010\bara.jpg" = 700MB }.GetEnumerator()) {
    $stor = [IO.File]::OpenWrite($fil.Key)
    $stor.SetLength($fil.Value)
    $stor.Close()
    (Get-Item $fil.Key).LastWriteTimeUtc = $tid
}

# Papperskorgens egna filer.
# Namnet följer språket i Windows.
$korgnamn = if ((Get-UICulture).TwoLetterISOLanguageName -eq 'sv') { 'Pixynk papperskorg' } else { 'Pixynk trashbin' }
$korg = "F:\$korgnamn"
$egna = "$korg\desktop.ini", "$korg\Pixynk.ico"
function Get-Avbild {
    $filer = @{}
    Get-ChildItem $kalla, 'F:\' -Recurse -Force -File -ErrorAction SilentlyContinue |
        Where-Object FullName -NotLike 'F:\System Volume Information*' |
        # Windows skapar sin egen papperskorg på en ny disk när det passar. Bara
        # den beskrivande filen undantas, så att något som slängs dit ändå syns.
        Where-Object FullName -NotLike 'F:\$RECYCLE.BIN\*\desktop.ini' |
        Where-Object FullName -NotIn $egna | ForEach-Object {
            $innehall = if ($_.Length -gt 1MB) { (Get-FileHash $_.FullName).Hash } else { [IO.File]::ReadAllText($_.FullName) }
            $filer[$_.FullName] = "$($_.LastWriteTimeUtc.Ticks)|$innehall"
        }
    $filer
}
# En fil ändras efter jämförelsen, när kopiering slås på för mapparna.
$tillaten = Join-Path $env:LOCALAPPDATA 'se.bildsynk.app\kopiering.json'
Remove-Item -Force -ErrorAction SilentlyContinue $tillaten
$andring = Start-ThreadJob {
    while (-not (Test-Path $using:tillaten)) { Start-Sleep -Milliseconds 100 }
    $fil = New-Item -Force -ItemType File -Path "$using:kalla\ändras.jpg" -Value 'efter jämförelsen'
    $fil.LastWriteTimeUtc = ($using:tid).AddYears(1)
}

$vantat = Get-Avbild
$vantat["$kalla\ändras.jpg"] = "$($tid.AddYears(1).Ticks)|efter jämförelsen"
$gammal = $vantat["$mal\olika.jpg"]
$vantat["$mal\Öland\ny å.jpg"] = $vantat["$kalla\Öland\ny å.jpg"]
$vantat["$mal\olika.jpg"] = $vantat["$kalla\olika.jpg"]
$vantat["$kalla\2010\bara.jpg"] = $vantat["$mal\2010\bara.jpg"]

# Filtering Platform Connection, som har olika namn på olika språk.
$granskning = '{0CCE9226-69AE-11D9-BED3-505054503030}'
auditpol /set /subcategory:$granskning /success:enable /failure:enable | Out-Null
if ($LASTEXITCODE) { throw 'Windows kunde inte logga anslutningar' }
$start = Get-Date
Enable-Styrning $App
$skript = Get-Skript "$PSScriptRoot\prova_kopiera.js"
$svar = [ordered]@{}
$mappar = @{ kalla = $kalla; mal = $mal } | ConvertTo-Json -Compress
$svar.klar = Invoke-Fonster $App "($skript)('kopiera', $mappar)"
Receive-Job $andring -Wait -AutoRemoveJob
$svar.rapport = Invoke-Fonster $App "($skript)('rapport', $mappar)"
$svar.GetEnumerator() | ForEach-Object { Write-Host "--- $($_.Key) ---`n$($_.Value)" }
if ($svar.klar -notmatch 'ändras\.jpg: Filen har ändrats sedan jämförelsen') { throw 'En ändrad fil nekades inte' }
if ($svar.klar -notmatch '1 ersätts' -or $svar.klar -notmatch 'Provkörningen stämmer') { throw 'Fel i planen' }
# Samma rapport direkt efter kopieringen och när den öppnas senare.
foreach ($rapport in $svar.klar, $svar.rapport) {
    foreach ($krav in 'Allt är kopierat och verifierat', '(?s)Källa.*1 ny fil i 1 mapp.*2010.*bara\.jpg.*Mål.*1 ny fil, 1 ny tom mapp, 1 ersatt fil i 3 mappar',
        '(?s)Öland.*ny å\.jpg', "(?s)olika\.jpg.*F:\\$korgnamn\\") {
        if ($rapport -notmatch $krav) { throw "Fel i rapporten: $krav saknas" }
    }
}

if (-not (Test-Path "$mal\Familj\Höst")) { throw 'Den tomma mappen skapades inte' }
$nu = Get-Avbild
$undan = @($nu.Keys | Where-Object { $_ -like "$korg\????-*\olika.jpg" })
if ($undan.Count -ne 1 -or $nu[$undan[0]] -ne $gammal) { throw 'Den ersatta filen är inte i papperskorgen' }
$historik = @($nu.Keys | Where-Object { $_ -like "$korg\Historik\*.jsonl" })
if ($historik.Count -ne 1) { throw 'Papperskorgen saknar historik' }
foreach ($fil in $egna) {
    if ((Get-Item -Force $fil).Attributes -notmatch 'Hidden.*System') { throw "$fil syns i Utforskaren" }
}
if ((Get-Item $korg).Attributes -notmatch 'ReadOnly') { throw 'Papperskorgen visar inte sin ikon' }
$vantat[$undan[0]] = $gammal
$vantat[$historik[0]] = $nu[$historik[0]]
function Test-Avbild([hashtable] $Vantat, [hashtable] $Nu, [string] $Vad) {
    $skillnad = Compare-Object @($Vantat.GetEnumerator() | ForEach-Object { "$($_.Key)|$($_.Value)" }) @(
        $Nu.GetEnumerator() | ForEach-Object { "$($_.Key)|$($_.Value)" })
    if ($skillnad) {
        $skillnad | ForEach-Object { Write-Host "$($_.SideIndicator) $($_.InputObject)" }
        throw "Filerna stämmer inte: $Vad"
    }
}
Test-Avbild $vantat $nu 'efter kopieringen'
Write-Host 'Bara filerna i planen är kopierade, och den ersatta filen är i papperskorgen'

# En fil flyttas dit och tillbaka, en ersatt fil byts tillbaka, en kopiering
# ångras och de nya filerna raderas. Allt annat ska vara orört.
$svar.papperskorg = Invoke-Fonster $App "($skript)('papperskorg', $mappar)"
Write-Host "--- papperskorg ---`n$($svar.papperskorg)"
$vantat.Remove($undan[0])
$vantat.Remove($historik[0])
$vantat["$mal\olika.jpg"] = $gammal
$vantat.Remove("$kalla\2010\bara.jpg")
Test-Avbild $vantat (Get-Avbild) 'efter papperskorgen'
Write-Host 'Bara den ångrade kopian och den utbytta filen är raderade'

# En stor fil pausas mitt i kopieringen. Den blir klar i ett nytt fönster.
$kopian = "$kalla\2010\bara.jpg"
Write-Host "--- pausa ---`n$(Invoke-Fonster $App "($skript)('pausa', $mappar)")"
if (Test-Path $kopian) { throw 'Den pausade filen blev kopierad' }
if (Get-ChildItem "$kalla\2010" -ErrorAction SilentlyContinue) { throw 'En halvfärdig kopia ligger kvar i källan' }
Write-Host "--- fortsatt ---`n$(Invoke-Fonster $App "($skript)('fortsatt', $mappar)")"
if ((Get-FileHash $kopian).Hash -ne (Get-FileHash "$mal\2010\bara.jpg").Hash) { throw 'Kopian är inte lik originalet' }
$vantat[$kopian] = $vantat["$mal\2010\bara.jpg"]
Test-Avbild $vantat (Get-Avbild) 'efter pausen'
Write-Host 'Den pausade kopieringen blev klar efter en omstart av fönstret'

# En känd anslutning visar att loggningen fungerar.
& "$env:SystemRoot\System32\curl.exe" -sS -o NUL https://github.com
Start-Sleep -Seconds 3
$anslutningar = @(Get-WinEvent -FilterHashtable @{ LogName = 'Security'; Id = 5156, 5157; StartTime = $start } |
    Where-Object { $_.Properties[5].Value -notin '127.0.0.1', '::1' } |
    ForEach-Object { "$(Split-Path -Leaf $_.Properties[1].Value) -> $($_.Properties[5].Value):$($_.Properties[6].Value)" })
auditpol /set /subcategory:$granskning /success:disable /failure:disable | Out-Null

if (-not ($anslutningar -like 'curl.exe -> *')) { throw 'Loggningen av anslutningar fungerade inte' }
$otillatna = @($anslutningar | Where-Object { $_ -match '^(rclone|pixynk|msedgewebview2)\.exe ' })
Write-Host "Anslutningar från appen, WebView2 och rclone: $($otillatna.Count)"
if ($otillatna) { $otillatna | Write-Host; throw 'Appen anslöt till en annan dator' }
