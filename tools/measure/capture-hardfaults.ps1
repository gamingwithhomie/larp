<#
.SYNOPSIS
Captures a short Windows ETW trace of LARP hard faults and disk activity.

.DESCRIPTION
Starts the built-in WPR GeneralProfile and DiskIO profiles in file mode, waits for
DurationSeconds so the user can reproduce a paging hitch, then saves a compressed ETL.
The script never stops an existing recording: WPR start errors are surfaced unchanged.
Run from an elevated PowerShell window. ETL traces may contain local paths and process metadata.

.EXAMPLE
.\capture-hardfaults.ps1 -DurationSeconds 180
#>
[CmdletBinding()]
param(
    [ValidateRange(15, 3600)]
    [int]$DurationSeconds = 180,
    [string]$OutputPath,
    [switch]$ValidateOnly
)

$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    $destination = [Environment]::GetFolderPath('Desktop')
    if ([string]::IsNullOrWhiteSpace($destination)) {
        $destination = $env:TEMP
    }
    $OutputPath = Join-Path $destination ('larp-hardfaults-{0}.etl' -f (Get-Date -Format 'yyyyMMdd-HHmmss'))
}
$OutputPath = [System.IO.Path]::GetFullPath($OutputPath)
$startArguments = @('-start', 'GeneralProfile', '-start', 'DiskIO', '-filemode')
$stopArguments = @('-stop', $OutputPath, 'LARP high-commit hard-fault capture', '-compress')

if ($ValidateOnly) {
    [pscustomobject]@{
        DurationSeconds = $DurationSeconds
        OutputPath = $OutputPath
        StartArguments = $startArguments
        StopArguments = $stopArguments
    } | ConvertTo-Json -Compress
    return
}

$wpr = Get-Command 'wpr.exe' -ErrorAction SilentlyContinue
if ($null -eq $wpr) {
    throw 'Windows Performance Recorder (wpr.exe) was not found. Install the Windows Performance Toolkit.'
}
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run PowerShell as Administrator before starting a WPR kernel trace.'
}
if (Test-Path -LiteralPath $OutputPath) {
    throw "Refusing to overwrite existing trace: $OutputPath"
}
$parent = Split-Path -Parent $OutputPath
if (-not (Test-Path -LiteralPath $parent)) {
    New-Item -ItemType Directory -Path $parent -Force | Out-Null
}

Write-Host "Starting WPR GeneralProfile + DiskIO for $DurationSeconds seconds."
Write-Host 'Start reproducing the hitch now. The trace stops automatically; do not start another WPR recording.'
& $wpr.Source @startArguments
if ($LASTEXITCODE -ne 0) {
    throw "WPR could not start the capture (exit $LASTEXITCODE). An existing recording, if any, was not stopped. Run 'wpr -status' for details."
}

$started = $true
try {
    $deadline = [DateTime]::UtcNow.AddSeconds($DurationSeconds)
    $lastAnnounced = -1
    while ([DateTime]::UtcNow -lt $deadline) {
        $remaining = [int][Math]::Ceiling(($deadline - [DateTime]::UtcNow).TotalSeconds)
        if (($remaining -eq $DurationSeconds) -or (($remaining % 15) -eq 0 -and $remaining -ne $lastAnnounced)) {
            Write-Host ("Capture running: {0}s remaining" -f $remaining)
            $lastAnnounced = $remaining
        }
        Start-Sleep -Seconds 1
    }
}
finally {
    if ($started) {
        Write-Host "Stopping WPR and writing $OutputPath"
        & $wpr.Source @stopArguments
        if ($LASTEXITCODE -ne 0) {
            throw "WPR failed to stop/save the trace (exit $LASTEXITCODE). Run 'wpr -status' before retrying."
        }
    }
}
Write-Host "Saved hard-fault trace: $OutputPath"
