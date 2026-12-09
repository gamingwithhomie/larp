#requires -Version 5.1
$ErrorActionPreference = 'Stop'

$captureScript = Join-Path (Split-Path -Parent $PSScriptRoot) 'capture-memory.ps1'
if (-not (Test-Path -LiteralPath $captureScript)) {
    throw "Capture script not found: $captureScript"
}

$outputPath = Join-Path $env:TEMP "larp-memory-smoke-$PID.csv"
try {
    & $captureScript -ProcessId $PID -Samples 2 -IntervalSeconds 1 -OutputPath $outputPath | Out-Null

    $rows = @(Import-Csv -LiteralPath $outputPath)
    if ($rows.Count -ne 2) {
        throw "Expected 2 samples, got $($rows.Count)."
    }

    foreach ($field in @(
        'Timestamp',
        'ProcessId',
        'AvailableMBytes',
        'CommittedBytes',
        'CommitLimit',
        'ProcessPrivateBytes',
        'ProcessWorkingSetBytes'
    )) {
        if ([string]::IsNullOrWhiteSpace($rows[0].$field)) {
            throw "Required field '$field' is empty."
        }
    }

    if ([int]$rows[0].ProcessId -ne $PID) {
        throw "Expected PID $PID, got $($rows[0].ProcessId)."
    }

    Write-Output "PASS: captured $($rows.Count) samples for PID $PID."
}
finally {
    Remove-Item -LiteralPath $outputPath -Force -ErrorAction SilentlyContinue
}
