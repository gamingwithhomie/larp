$ErrorActionPreference = 'Stop'

$verifier = Join-Path (Split-Path -Parent $PSScriptRoot) 'verify-release.ps1'
$pwsh = (Get-Command pwsh -ErrorAction Stop).Source
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ("larp-release-verifier-test-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp | Out-Null

function Assert-ManifestRejected([string]$line, [string]$reason) {
    [System.IO.File]::WriteAllText($manifest, "$line`n", [System.Text.UTF8Encoding]::new($false))
    & $pwsh -NoProfile -File $verifier -ManifestPath $manifest -AssetDirectory $temp 2>$null
    if ($LASTEXITCODE -eq 0) {
        throw "Invalid manifest unexpectedly passed verification: $reason"
    }
}

try {
    $assetName = 'release asset with spaces.zip'
    $assetPath = Join-Path $temp $assetName
    [System.IO.File]::WriteAllBytes($assetPath, [System.Text.Encoding]::UTF8.GetBytes('verified release asset'))
    $hash = (Get-FileHash -LiteralPath $assetPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $manifest = Join-Path $temp 'SHA256SUMS.txt'
    [System.IO.File]::WriteAllText($manifest, "$hash  $assetName`n", [System.Text.UTF8Encoding]::new($false))

    & $pwsh -NoProfile -File $verifier -ManifestPath $manifest -AssetDirectory $temp
    if ($LASTEXITCODE -ne 0) {
        throw "Valid checksum manifest failed with exit code $LASTEXITCODE."
    }

    [System.IO.File]::AppendAllText($assetPath, 'tampered')
    & $pwsh -NoProfile -File $verifier -ManifestPath $manifest -AssetDirectory $temp 2>$null
    if ($LASTEXITCODE -eq 0) {
        throw 'Tampered asset unexpectedly passed checksum verification.'
    }

    Assert-ManifestRejected "$hash  ..\outside.txt" 'path traversal'
    foreach ($unsafeName in @('NUL.txt', 'bad?name.zip', 'trailing.', 'SHA256SUMS.txt')) {
        Assert-ManifestRejected "$hash  $unsafeName" $unsafeName
    }
    Assert-ManifestRejected "$hash  $assetName`n$hash  $assetName" 'duplicate filename'

    Write-Host 'Release checksum verifier tests passed.'
}
finally {
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
}