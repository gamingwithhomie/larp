<#
.SYNOPSIS
  The elevated half of profile-larp-cpu.ps1: starts samply on one process, waits, and stops
  only what it started. Run by profile-larp-cpu.ps1 through an administrator prompt; the
  paths arrive as -File parameters, never pasted into script text.
#>
param(
    [Parameter(Mandatory)][string]$Samply,
    [Parameter(Mandatory)][int]$ProcessId,
    [Parameter(Mandatory)][int]$RateHz,
    [Parameter(Mandatory)][int]$DurationS,
    [Parameter(Mandatory)][string]$Out,
    [Parameter(Mandatory)][string]$Log
)
$ErrorActionPreference = 'Continue'
Start-Transcript -LiteralPath $Log -Force | Out-Null
try {
    # samply's ETW recording uses the system's single "NT Kernel Logger" session. If something
    # else (another profiler, WPR/xperf, a vendor tool) already holds it, leave it alone.
    logman query 'NT Kernel Logger' -ets *> $null
    if ($LASTEXITCODE -eq 0) {
        "the NT Kernel Logger session is already in use by another tool; not recording"
        return
    }
    # Quote each argument for the command line (a path may contain spaces or apostrophes;
    # Windows paths cannot contain a double quote).
    $argv = @('record', '-p', "$ProcessId", '-r', "$RateHz", '-s', '-o', "`"$Out`"")
    $s = Start-Process -FilePath $Samply -PassThru -WindowStyle Hidden -ArgumentList $argv
    "samply pid $($s.Id) recording pid $ProcessId for $DurationS s"
    Start-Sleep -Seconds $DurationS
    # Only the samply this script started. It waits for Ctrl+C on Windows, so it is stopped
    # here; the kernel trace it leaves is converted afterwards with `samply import`.
    if (-not $s.HasExited) { Stop-Process -Id $s.Id -Force }
    Start-Sleep -Seconds 2
    # The session was free before samply started, so the one running now is samply's.
    logman query 'NT Kernel Logger' -ets *> $null
    if ($LASTEXITCODE -eq 0) { logman stop 'NT Kernel Logger' -ets }
    Get-ChildItem -LiteralPath (Split-Path -Parent $Out) | ForEach-Object { "$($_.Name) $($_.Length)" }
} finally {
    Stop-Transcript | Out-Null
}
