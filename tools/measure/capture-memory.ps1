#requires -Version 5.1
<#
Capture host memory and paging counters while LARP is running.

The process counter is filtered in PowerShell, not through Get-CimInstance -Filter.
This avoids WQL query parsing failures seen with some PerfProc provider versions.
#>
[CmdletBinding()]
param(
    [int]$ProcessId = 0,
    [string]$ProcessName = 'larp',
    [ValidateRange(1, 86400)]
    [int]$Samples = 900,
    [ValidateRange(1, 60)]
    [int]$IntervalSeconds = 1,
    [string]$OutputPath = ''
)

$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    if ([string]::IsNullOrWhiteSpace($env:TEMP)) {
        throw 'TEMP is not set. Pass an explicit -OutputPath.'
    }
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $OutputPath = Join-Path $env:TEMP "larp-memory-$stamp.csv"
}

if ($ProcessId -le 0) {
    $processes = @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue)
    if ($processes.Count -eq 0) {
        throw "No process named '$ProcessName' is running. Start LARP or pass -ProcessId."
    }
    if ($processes.Count -gt 1) {
        $processes | Select-Object Id, ProcessName, Path | Format-Table -AutoSize
        throw "Found multiple '$ProcessName' processes. Re-run with -ProcessId."
    }
    $ProcessId = [int]$processes[0].Id
}

$process = Get-Process -Id $ProcessId -ErrorAction Stop
$OutputPath = [System.IO.Path]::GetFullPath($OutputPath)
$outputDirectory = Split-Path -Parent $OutputPath
if (-not [string]::IsNullOrWhiteSpace($outputDirectory) -and -not (Test-Path -LiteralPath $outputDirectory)) {
    New-Item -ItemType Directory -Path $outputDirectory -Force | Out-Null
}
if (Test-Path -LiteralPath $OutputPath) {
    throw "Output already exists: $OutputPath. Choose a new -OutputPath to avoid overwriting a capture."
}

Write-Output "Capturing PID $ProcessId ($($process.ProcessName))"
Write-Output "Output: $OutputPath"
Write-Output "Samples: $Samples at approximately $IntervalSeconds second intervals"

$processCountersAvailable = $true
$captured = 0

for ($i = 0; $i -lt $Samples; $i++) {
    $memory = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfOS_Memory -ErrorAction Stop
    $paging = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfOS_PagingFile -ErrorAction Stop |
        Where-Object { $_.Name -eq '_Total' } |
        Select-Object -First 1

    $currentProcess = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    $processCounters = $null
    if ($processCountersAvailable) {
        try {
            # Avoid WQL -Filter here: filter the provider result by its numeric PID.
            $processCounters = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfProc_Process -ErrorAction Stop |
                Where-Object { $_.IDProcess -eq $ProcessId } |
                Select-Object -First 1
        }
        catch {
            $processCountersAvailable = $false
            Write-Warning "Per-process performance counters are unavailable; Get-Process memory values will still be recorded. $($_.Exception.Message)"
        }
    }

    $row = [pscustomobject]@{
        Timestamp = (Get-Date).ToString('o')
        ProcessId = $ProcessId
        AvailableMBytes = $memory.AvailableMBytes
        CommittedBytes = $memory.CommittedBytes
        CommitLimit = $memory.CommitLimit
        PagesInputPersec = $memory.PagesInputPersec
        PageReadsPersec = $memory.PageReadsPersec
        PagesOutputPersec = $memory.PagesOutputPersec
        PageWritesPersec = $memory.PageWritesPersec
        PagefileUsagePct = if ($paging) { $paging.PercentUsage } else { $null }
        ProcessPrivateBytes = if ($processCounters) {
            $processCounters.PrivateBytes
        } elseif ($currentProcess) {
            $currentProcess.PrivateMemorySize64
        } else {
            $null
        }
        ProcessWorkingSetPrivate = if ($processCounters) { $processCounters.WorkingSetPrivate } else { $null }
        ProcessWorkingSetBytes = if ($currentProcess) { $currentProcess.WorkingSet64 } else { $null }
        ProcessPageFaultsPersec = if ($processCounters) { $processCounters.PageFaultsPersec } else { $null }
    }

    if ($captured -eq 0) {
        $row | Export-Csv -LiteralPath $OutputPath -NoTypeInformation -Encoding UTF8
    }
    else {
        $row | Export-Csv -LiteralPath $OutputPath -NoTypeInformation -Encoding UTF8 -Append
    }

    $captured++
    if (($captured % 30) -eq 0) {
        Write-Output "Captured $captured/$Samples samples..."
    }
    if ($captured -lt $Samples) {
        Start-Sleep -Seconds $IntervalSeconds
    }
}

Write-Output "Capture complete: $captured samples saved to $OutputPath"
