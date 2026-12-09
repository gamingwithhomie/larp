# Builds larp's achievements list (crates/larp-hle/src/achievements.rs) from your own copy of
# the title's trophy set: a folder holding tropconf.json, tropmeta_<language>.json and
# tropNNNN.png. The source folder is only read. Windows only: the icons are converted with
# System.Drawing (see docs/achievements.md for Linux / Proton).
#
#   pwsh tools\achievements-pack\make-pack.ps1 -Source <trophy folder> -Out <larp folder>\achievements
#
# Writes <Out>\achievements.tsv (id, grade, hidden, target, progressive, name, detail) and
# <Out>\icons\tropNNNN.rgba (128 x 128 straight RGBA, rows top to bottom, NNNN the id padded
# to four digits). larp keeps what
# has been unlocked in <Out>\progress.txt, which this script never touches.
param(
    [Parameter(Mandatory = $true)][string]$Source,
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$Language = 'en-US'
)
# The icon side larp reads (achievements.rs, Pack::side).
$Size = 128
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force (Join-Path $Out 'icons') | Out-Null

$conf = Get-Content -Raw -Encoding UTF8 (Join-Path $Source 'tropconf.json') | ConvertFrom-Json
$metaPath = Join-Path $Source "tropmeta_$Language.json"
if (-not (Test-Path $metaPath)) { $metaPath = Join-Path $Source 'tropmeta_en-US.json' }
$meta = Get-Content -Raw -Encoding UTF8 $metaPath | ConvertFrom-Json
$text = @{}
foreach ($t in $meta.metadata.trophyMetadata) { $text[$t.id] = $t }

function Clean([string]$s) { ($s -replace "[`t`r`n]+", ' ').Trim() }

$lines = @("# id`tgrade`thidden`ttarget`tprogressive`tname`tdetail")
foreach ($t in $conf.trophies) {
    $u = $t.unlockCondition
    $target = if ($u) { $u.targetValue } else { 1 }
    $progressive = if ($u -and $u.progressive) { 1 } else { 0 }
    $m = $text[$t.id]
    $lines += "$([int]$t.id)`t$(([string]$t.grade).Trim().Substring(0, 1).ToUpperInvariant())`t$([int][bool]$t.hidden)`t$target`t$progressive`t$(Clean $m.name)`t$(Clean $m.detail)"
}
[IO.File]::WriteAllText((Join-Path $Out 'achievements.tsv'), ($lines -join "`n") + "`n", (New-Object Text.UTF8Encoding($false)))

function Convert-Icon([string]$png, [string]$rgba) {
    $img = [System.Drawing.Image]::FromFile($png)
    try {
        $bmp = New-Object System.Drawing.Bitmap $Size, $Size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.DrawImage($img, 0, 0, $Size, $Size)
        $g.Dispose()
        $data = $bmp.LockBits((New-Object System.Drawing.Rectangle 0, 0, $Size, $Size),
            [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $bytes = New-Object byte[] ($Size * $Size * 4)
        for ($y = 0; $y -lt $Size; $y++) {
            [System.Runtime.InteropServices.Marshal]::Copy([IntPtr]($data.Scan0.ToInt64() + $y * $data.Stride), $bytes, $y * $Size * 4, $Size * 4)
        }
        $bmp.UnlockBits($data)
        $bmp.Dispose()
        for ($i = 0; $i -lt $bytes.Length; $i += 4) { $b = $bytes[$i]; $bytes[$i] = $bytes[$i + 2]; $bytes[$i + 2] = $b }
        [IO.File]::WriteAllBytes($rgba, $bytes)
    } finally { $img.Dispose() }
}

foreach ($t in $conf.trophies) {
    # The id may be "0001" or 1 in tropconf.json; larp reads icons\tropNNNN.rgba either way.
    $nnnn = ([int]$t.id).ToString('D4')
    $png = Join-Path $Source "trop$nnnn.png"
    if (-not (Test-Path $png)) { $png = Join-Path $Source "trop$($t.id).png" }
    Convert-Icon $png (Join-Path $Out "icons\trop$nnnn.rgba")
}
$icon0 = Get-ChildItem $Source -Filter 'icon0*.png' | Select-Object -First 1
if ($icon0) { Convert-Icon $icon0.FullName (Join-Path $Out 'icons\game.rgba') }
"achievements list: $($conf.trophies.Count) entries ($Language) in $Out"

# The popup sound that ships with the pack (any sound.wav already in -Out is kept).
$sound = Join-Path $PSScriptRoot 'sound.wav'
if ((Test-Path $sound) -and -not (Test-Path (Join-Path $Out 'sound.wav'))) { Copy-Item $sound (Join-Path $Out 'sound.wav') }
