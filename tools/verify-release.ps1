<#
.SYNOPSIS
Verifies every asset listed in a SHA256SUMS.txt release manifest.

.DESCRIPTION
Checks local release files against a sha256sum-compatible manifest. Filenames
must be flat Windows-safe asset names; absolute paths and traversal entries are
rejected before any file is opened.

.EXAMPLE
pwsh -NoProfile -File tools/verify-release.ps1 -ManifestPath .\SHA256SUMS.txt
#>

[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string]$ManifestPath,

    [Parameter()]
    [string]$AssetDirectory
)

$ErrorActionPreference = 'Stop'

$manifest = (Resolve-Path -LiteralPath $ManifestPath).Path
if ([string]::IsNullOrWhiteSpace($AssetDirectory)) {
    $AssetDirectory = Split-Path -Parent $manifest
}

$root = (Resolve-Path -LiteralPath $AssetDirectory).Path
if (-not (Test-Path -LiteralPath $root -PathType Container)) {
    throw "Asset directory does not exist: $root"
}

$seen = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
$verified = 0
$lineNumber = 0
$reservedNames = @('CON', 'PRN', 'AUX', 'NUL') + (1..9 | ForEach-Object { "COM$_"; "LPT$_" })

foreach ($line in [System.IO.File]::ReadAllLines($manifest)) {
    $lineNumber++
    if ([string]::IsNullOrWhiteSpace($line)) {
        continue
    }

    if ($line -notmatch '^(?<hash>[A-Fa-f0-9]{64})  (?<name>.+)$') {
        throw "Invalid SHA256SUMS.txt entry at line ${lineNumber}. Expected: 64-hex-digest, two spaces, filename."
    }

    $expected = $Matches.hash.ToUpperInvariant()
    $name = $Matches.name
    $reservedStem = $name.Split('.')[0].ToUpperInvariant()
    if (
        $name -in @('.', '..', 'SHA256SUMS.txt') -or
        [System.IO.Path]::IsPathRooted($name) -or
        [System.IO.Path]::GetFileName($name) -cne $name -or
        $name -match '[<>:"/\\|?*\x00-\x1F]' -or
        $name.EndsWith(' ') -or
        $name.EndsWith('.') -or
        $reservedStem -in $reservedNames
    ) {
        throw "Unsafe asset filename at line ${lineNumber}: $name"
    }

    if (-not $seen.Add($name)) {
        throw "Duplicate asset filename in manifest at line ${lineNumber}: $name"
    }

    $assetPath = Join-Path $root $name
    if (-not (Test-Path -LiteralPath $assetPath -PathType Leaf)) {
        throw "Release asset is missing: $name"
    }

    $asset = Get-Item -LiteralPath $assetPath -Force
    if (($asset.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw "Release asset must not be a symlink or reparse point: $name"
    }
    $actual = (Get-FileHash -LiteralPath $assetPath -Algorithm SHA256).Hash
    if ($actual -cne $expected) {
        throw "SHA-256 mismatch for $name. Expected $expected, got $actual."
    }

    Write-Host "OK  $name"
    $verified++
}

if ($verified -eq 0) {
    throw 'The checksum manifest contains no asset entries.'
}

Write-Host "Verified $verified release asset(s)."