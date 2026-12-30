# Provar Verifiera, tomma mappar och schemat i det riktiga fönstret och med
# Windows riktiga Schemaläggare. Använder disken F: från prova_kopiera.ps1.
param([Parameter(Mandatory)] [string] $App)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Körs bara på GitHubs tillfälliga dator' }
. "$PSScriptRoot\styr_fonster.ps1"

$kalla = 'C:\Prov\Schemakälla'
$mal = 'F:\Schemamål'
$tid = [datetime]::new(2010, 2, 6, 12, 0, 0, [DateTimeKind]::Utc)
function Ny-Fil([string] $Namn, [string] $Text) {
    $fil = New-Item -Force -ItemType File -Path $Namn -Value $Text
    $fil.LastWriteTimeUtc = $tid
}
Ny-Fil "$kalla\lika.jpg" 'samma innehåll'
Ny-Fil "$mal\lika.jpg" 'samma innehåll'
# Samma bild i två olika mappar. Den ska finnas på båda platserna efteråt.
Ny-Fil "$kalla\2010\samma.jpg" 'samma bild i två mappar'
Ny-Fil "$mal\2011\samma.jpg" 'samma bild i två mappar'
Ny-Fil "$kalla\krock.txt" 'ändras på båda sidor'
$null = New-Item -ItemType Directory "$kalla\Familj\Höst"
function Get-Namn([string] $Mapp) {
    @(Get-ChildItem $Mapp -Recurse -File | ForEach-Object { $_.FullName.Substring($Mapp.Length + 1) } | Sort-Object) -join ', '
}

$egen = Join-Path $env:LOCALAPPDATA 'se.bildsynk.app'
$uppgift = "Pixynk $env:USERNAME"
Enable-Styrning $App
$skript = Get-Skript "$PSScriptRoot\prova_schema.js"
$mappar = @{ kalla = $kalla; mal = $mal } | ConvertTo-Json -Compress
Write-Host "--- borja ---`n$(Invoke-Fonster $App "($skript)('borja', $mappar)")"
if ((Get-Namn $mal) -ne '2011\samma.jpg, lika.jpg') { throw "Något kopierades för tidigt: $(Get-Namn $mal)" }

# Uppgiften ska inte kräva mer än användaren själv, och aldrig väcka datorn.
$inlagd = Get-ScheduledTask -TaskName $uppgift
if ($inlagd.Principal.RunLevel -ne 'Limited' -or $inlagd.Principal.LogonType -ne 'Interactive') { throw 'Uppgiften har fel rättigheter' }
if ($inlagd.Settings.WakeToRun -or -not $inlagd.Settings.StartWhenAvailable) { throw 'Uppgiften har fel inställningar' }
if ($inlagd.Settings.DisallowStartIfOnBatteries -or $inlagd.Actions[0].Execute -ne $App -or $inlagd.Actions[0].Arguments -ne '--schema') { throw 'Uppgiften startar fel program' }

Ny-Fil "$kalla\Öland\ny å.txt" 'ny i källan'
Ny-Fil "$mal\ny i målet.jpg" 'ny i målet'
# En skada som varken syns på storlek eller tid.
Ny-Fil "$mal\lika.jpg" 'samma innehålL'

# Som om datorn hade sovit när det var dags.
$lagen = Join-Path $egen 'schemalage.json'
# Schemat som är på är det första. Kopian är avstängd och ska inte köras.
$id = (Get-Content -Raw -Encoding utf8 (Join-Path $egen 'profiler.json') | ConvertFrom-Json).profiler.scheman[0].id
function Set-Forsenat {
    $nu = Get-Content -Raw -Encoding utf8 $lagen | ConvertFrom-Json -AsHashtable
    foreach ($lage in $nu.Values) { $lage.till = 0 }
    $nu[$id].Remove('korning')
    Set-Content -Encoding utf8NoBOM $lagen ($nu | ConvertTo-Json -Depth 10)
}
Set-Forsenat

function Wait-Korning([int] $Sekunder) {
    for ($i = 0; $i -lt $Sekunder; $i++) {
        Start-Sleep -Seconds 1
        $klar = (Get-Content -Raw -Encoding utf8 $lagen | ConvertFrom-Json -AsHashtable)[$id].korning.klar
        if ($klar) {
            # Pixynk är kvar en stund, så att notisen går att klicka på.
            Start-Sleep -Seconds 3
            Get-Process bildsynk -ErrorAction SilentlyContinue | Stop-Process -Force
            return $true
        }
    }
    $false
}
Start-ScheduledTask -TaskName $uppgift
if (Wait-Korning 45) {
    Write-Host 'Windows Schemaläggaren startade Pixynk, som körde schemat'
} else {
    # Uppgiften körs bara för en inloggad användare, och det är inte säkert att
    # GitHubs dator har någon. Prova då resten utan Schemaläggaren.
    $svar = (Get-ScheduledTaskInfo -TaskName $uppgift).LastTaskResult
    Write-Host "::warning::Schemaläggaren startade inte Pixynk här (svar $svar)"
    Get-Process bildsynk -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Process -FilePath $App -ArgumentList '--schema'
    if (-not (Wait-Korning 45)) { throw 'Schemat kördes inte klart' }
}
if ((Get-Content -Raw -Encoding utf8 $lagen | ConvertFrom-Json -AsHashtable).Values.Where({ $_.korning }).Count -ne 1) { throw 'Det avstängda schemat kördes' }
$vantat = '2010\samma.jpg, 2011\samma.jpg, krock.txt, lika.jpg, ny i målet.jpg, Öland\ny å.txt'
foreach ($mapp in $kalla, $mal) {
    if ((Get-Namn $mapp) -ne $vantat) { throw "Fel filer i ${mapp}: $(Get-Namn $mapp)" }
}
if (-not (Test-Path "$mal\Familj\Höst")) { throw 'Den tomma mappen skapades inte' }

# Notisen om resultatet ska ligga i Windows. Windows PowerShell kan fråga.
$fraga = '$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
[Windows.UI.Notifications.ToastNotificationManager]::History.GetHistory("se.bildsynk.app") | ForEach-Object { $_.Content.GetXml() }'
$notiser = (powershell.exe -NoProfile -Command $fraga 2>&1) -join "`n"
Write-Host "--- notiser ---`n$notiser"
if ($notiser -notmatch 'Varje kväll är klart') { Write-Host '::warning::Notisen syns inte i Windows här' }
$namnet = (Get-ItemProperty 'HKCU:\Software\Classes\AppUserModelId\se.bildsynk.app').DisplayName
if ($namnet -ne 'Pixynk') { throw "Notiserna har fel namn: $namnet" }

# Är det inte dags görs inget, och programmet avslutas.
$igen = Start-Process -FilePath $App -ArgumentList '--schema' -PassThru
if (-not $igen.WaitForExit(30000)) { throw 'Pixynk avslutades inte' }

Write-Host "--- mitten ---`n$(Invoke-Fonster $App "($skript)('mitten', $mappar)")"

# En stor fil pausas mitt i kopieringen och blir klar efter Fortsätt.
$stor = [IO.File]::Create("$kalla\stor.bin")
$stor.SetLength(1000MB)
$stor.Close()
Write-Host "--- pausa ---`n$(Invoke-Fonster $App "($skript)('pausa', $mappar)")"
if ((Get-FileHash "$kalla\stor.bin").Hash -ne (Get-FileHash "$mal\stor.bin").Hash) { throw 'Kopian är inte lik originalet efter pausen' }
if (Get-ChildItem $mal -Recurse -Force -Filter '*.partial') { throw 'En halvfärdig kopia ligger kvar' }
Remove-Item "$kalla\stor.bin", "$mal\stor.bin"

# Åt båda håll: en raderad fil och en tom mapp följer med, en ändrad fil ersätter
# den gamla, och en som är ändrad på båda sidor får vara.
function Edit-Fil([string] $Namn, [string] $Text) { [IO.File]::WriteAllText($Namn, $Text) }
Remove-Item "$mal\ny i målet.jpg"
Remove-Item "$mal\Familj\Höst"
Edit-Fil "$mal\Öland\ny å.txt" 'ändrad i målet'
Edit-Fil "$kalla\krock.txt" 'ändrad i källan'
Edit-Fil "$mal\krock.txt" 'ändrad i målet också'
Set-Forsenat
Start-Process -FilePath $App -ArgumentList '--schema'
if (-not (Wait-Korning 45)) { throw 'Schemat kördes inte klart efter ändringarna' }
$vantat = '2010\samma.jpg, 2011\samma.jpg, krock.txt, lika.jpg, Öland\ny å.txt'
foreach ($mapp in $kalla, $mal) {
    if ((Get-Namn $mapp) -ne $vantat) { throw "Fel filer i ${mapp}: $(Get-Namn $mapp)" }
}
if ([IO.File]::ReadAllText("$kalla\Öland\ny å.txt") -cne 'ändrad i målet') { throw 'Ändringen följde inte med' }
if ([IO.File]::ReadAllText("$kalla\krock.txt") -cne 'ändrad i källan' -or [IO.File]::ReadAllText("$mal\krock.txt") -cne 'ändrad i målet också') { throw 'En fil som var ändrad på båda sidor ersattes' }
if (Test-Path "$kalla\Familj\Höst") { throw 'Den tomma mappen togs inte bort' }
# Den raderade och den ersatta filen ligger i papperskorgen.
$korgnamn = if ((Get-UICulture).TwoLetterISOLanguageName -eq 'sv') { 'Pixynk papperskorg' } else { 'Pixynk trashbin' }
$korg = Get-Namn (Join-Path (Split-Path $kalla) $korgnamn)
foreach ($namn in 'ny i målet.jpg', 'ny å.txt') {
    if ($korg -notlike "*$namn*") { throw "$namn finns inte i papperskorgen: $korg" }
}

Write-Host "--- sluta ---`n$(Invoke-Fonster $App "($skript)('sluta', $mappar)")"
if (Get-ScheduledTask -TaskName $uppgift -ErrorAction SilentlyContinue) { throw 'Uppgiften finns kvar fast alla scheman är avstängda' }
if ([IO.File]::ReadAllText("$mal\lika.jpg") -cne 'samma innehålL') { throw 'Verifieringen ändrade en fil' }
Write-Host 'Schemat åt båda håll, notisen och verifieringen fungerar'
