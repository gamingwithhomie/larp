$ErrorActionPreference = 'Stop'
$scriptPath = Join-Path $PSScriptRoot '..\capture-hardfaults.ps1'
$tokens = $null
$parseErrors = $null
[System.Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$tokens, [ref]$parseErrors) | Out-Null
if ($parseErrors.Count -gt 0) {
    throw ($parseErrors | ForEach-Object { $_.Message } | Out-String)
}

$outputPath = Join-Path $env:TEMP 'larp-hardfaults-smoke.etl'
$plan = (& $scriptPath -ValidateOnly -DurationSeconds 30 -OutputPath $outputPath) | ConvertFrom-Json
$expectedStart = @('-start', 'GeneralProfile', '-start', 'DiskIO', '-filemode')
$expectedStop = @('-stop', [System.IO.Path]::GetFullPath($outputPath), 'LARP high-commit hard-fault capture', '-compress')
if (($plan.StartArguments -join "`n") -ne ($expectedStart -join "`n")) {
    throw 'Unexpected WPR start arguments.'
}
if (($plan.StopArguments -join "`n") -ne ($expectedStop -join "`n")) {
    throw 'Unexpected WPR stop arguments.'
}
if ($plan.DurationSeconds -ne 30) {
    throw 'DurationSeconds was not preserved.'
}
Write-Output 'PASS: capture script parses and builds the expected WPR start/stop plan.'
