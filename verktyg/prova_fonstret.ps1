# Provar hela vägen i det riktiga fönstret: väljer två par påhittade mappar,
# sparar en profil, startar om appen, öppnar profilen och jämför.
param([Parameter(Mandatory)] [string] $App)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Körs bara på GitHubs tillfälliga dator' }
if (-not $env:BILDSYNK_DELNING) { throw 'BILDSYNK_DELNING saknas' }

$rot = Join-Path $env:RUNNER_TEMP 'Pixynk prov åäö'
$tid = [datetime]::new(2010, 2, 6, 12, 0, 0, [DateTimeKind]::Utc)
function Ny-Fil([string] $Namn, [string] $Text, [datetime] $Andrad = $tid) {
    $fil = New-Item -Force -ItemType File -Path (Join-Path $rot $Namn) -Value $Text
    $fil.LastWriteTimeUtc = $Andrad
}
Ny-Fil 'A1\2010\lika.jpg' 'samma'
Ny-Fil 'B1\2010\lika.jpg' 'samma'
Ny-Fil 'A1\2010\datum.jpg' 'samma'
Ny-Fil 'B1\2010\datum.jpg' 'samma' $tid.AddYears(15)
Ny-Fil 'A1\Privat\bort.jpg' 'bortvald'
Ny-Fil 'A1\._skrap.jpg' 'dold'
Ny-Fil 'A2\Öland\ny.jpg' 'bara i källan'
foreach ($film in 'film.avi', 'film.mov') {
    $mal = Join-Path $rot "A2\Öland\$film"
    Copy-Item "$PSScriptRoot\..\crates\testdata\bilder\$film" $mal
    [IO.File]::SetLastWriteTimeUtc($mal, $tid)
}

# En påhittad RAW-bild. Bilddatan är lika, men bara B har ett giltigt fotodatum
# och A är ändrad år 2084. Provar att det ExifTool som följer med appen fungerar.
function Ny-Raw([string] $Namn, [string] $Fotodatum, [datetime] $Andrad) {
    $text = [Text.Encoding]::ASCII.GetBytes("$Fotodatum`0")
    $falt = {
        param($Tagg, $Typ, $Antal, $Varde)
        [BitConverter]::GetBytes([uint16] $Tagg) + [BitConverter]::GetBytes([uint16] $Typ) +
        [BitConverter]::GetBytes([uint32] $Antal) + [BitConverter]::GetBytes([uint32] $Varde)
    }
    $rader = @(
        @(0x0100, 4, 8), @(0x0101, 4, 8), @(0x0102, 3, 8), @(0x0103, 3, 1), @(0x0106, 3, 1),
        @(0x0111, 4, (140 + $text.Count)), @(0x0116, 4, 8), @(0x0117, 4, 64), @(0x8769, 4, 122)
    )
    [byte[]] $data = [Text.Encoding]::ASCII.GetBytes('II*') + @(0, 8, 0, 0, 0, 9, 0)
    foreach ($rad in $rader) { $data += & $falt $rad[0] $rad[1] 1 $rad[2] }
    $data += @(0, 0, 0, 0, 1, 0)
    $data += & $falt 0x9003 2 $text.Count 140
    $data += @(0, 0, 0, 0) + $text + @(7) * 64
    $fil = New-Item -Force -ItemType File -Path (Join-Path $rot $Namn)
    [IO.File]::WriteAllBytes($fil.FullName, $data)
    [IO.File]::SetLastWriteTimeUtc($fil.FullName, $Andrad)
}
$raw = '2006\2006-07-28_30\bild.nef'
Ny-Raw "A1\$raw" '2000.01.01  00:00:00' $tid.AddYears(74)
Ny-Raw "B1\$raw" '2006:07:28 18:00:00' $tid
foreach ($bild in @('A1', 'monster1.jpg'), @('B1', 'monster2.jpg')) {
    $mal = Join-Path $rot "$($bild[0])\2010\olika.jpg"
    Copy-Item "$PSScriptRoot\..\crates\testdata\bilder\$($bild[1])" $mal
    [IO.File]::SetLastWriteTimeUtc($mal, $tid)
}
# En tom mapp på varje sida, och en på båda sidor som inte ska synas.
foreach ($mapp in 'B2', 'A1\2010\Höst', 'B1\2010\Vår', 'A1\2010\Båda', 'B1\2010\Båda') {
    New-Item -Force -ItemType Directory (Join-Path $rot $mapp) | Out-Null
}
$rapport = New-Item -Force -ItemType Directory (Join-Path $env:RUNNER_TEMP 'Rapporter åäö')

function Get-Avbild {
    Get-ChildItem $rot -Recurse -Force | Sort-Object FullName | ForEach-Object {
        $summa = if ($_.PSIsContainer) { '' } else { (Get-FileHash $_.FullName).Hash }
        # Tiden läses från själva filen eller mappen. Tiden i mapplistan kan
        # släpa efter i Windows.
        "$($_.FullName)|$([IO.File]::GetLastWriteTimeUtc($_.FullName).Ticks)|$summa"
    }
}

$mappar = @{
    ovanfor = $rot; forbjuden = $env:LOCALAPPDATA
    a1 = "$rot\A1"; b1 = "$rot\B1"; a2 = "$rot\A2"; b2 = "$rot\B2"; rapport = $rapport.FullName
    delning = $env:BILDSYNK_DELNING
} | ConvertTo-Json -Compress
. "$PSScriptRoot\styr_fonster.ps1"
$skript = Get-Skript "$PSScriptRoot\prova_fonstret.js"
Enable-Styrning $App

$fore = Get-Avbild
foreach ($steg in 'spara', 'oppna') {
    $par = @(Invoke-Fonster $App "($skript)('$steg', $mappar)")
    Write-Host "--- $steg ---"
    $par | ForEach-Object { Write-Host $_.text $_.beskrivning }
    if ($par[0].rader.'Ser likadana ut' -ne '1' -or $par[0].rader.'Bara datum skiljer' -ne '1' -or
        $par[0].rader.'Bara i Källa' -or $par[0].text -notmatch '1 bortvald mapp' -or
        $par[0].text -notmatch 'Dolda av filtret: 1 fil' -or
        $par[0].text -notmatch 'Tomma mappar:\s+1 bara i Källa, 1 bara i Mål' -or
        $par[0].rader.'Bara bildinformation skiljer' -ne '1' -or
        $par[0].text -notmatch 'Versionen i Mål är troligen bäst' -or
        $par[0].text -notmatch 'Ändringsdatumet i Källa ligger i framtiden') { throw 'Fel resultat för det första paret' }
    if ($par[1].rader.'Bara i Källa' -ne '3' -or $par[1].text -notmatch 'inga filer hittades') {
        throw 'Fel resultat för det andra paret'
    }
}
$html = @(Get-ChildItem $rapport -Filter 'Pixynk Prov *.html')
$csv = @(Get-ChildItem $rapport -Filter 'Pixynk Prov *.csv')
if ($html.Count -ne 1 -or $csv.Count -ne 1) { throw 'Rapporterna sparades inte' }
if ((Get-Content -Raw -Encoding utf8 $html[0].FullName) -notmatch 'Öland') { throw 'Fel innehåll i rapporten' }
if (Test-Path (Join-Path $env:LOCALAPPDATA 'se.bildsynk.app\kopiering.json')) { throw 'Kopiering slogs på för fel mappar' }
$andrat = Compare-Object $fore (Get-Avbild)
if ($andrat) {
    $andrat | ForEach-Object { Write-Host "$($_.SideIndicator) $($_.InputObject)" }
    throw 'Testmapparna har ändrats'
}
Write-Host 'Testmapparna är oförändrade'
