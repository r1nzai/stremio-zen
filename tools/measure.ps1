# Adds up what Stremio and Stremio Zen use, with every process each has started: Stremio's
# browser engine and server count too. Memory is what Task Manager's Processes tab shows
# (the private working set).
#
#   powershell -ExecutionPolicy Bypass -File tools\measure.ps1 "idle on Board"
#
# Both apps may be open; do the same thing in each. The figures are the middle of five looks,
# two seconds apart, and are added to target\measurements.csv.

param([string]$Doing = "")

$ErrorActionPreference = "Stop"
$Looks = 5

function Get-Tree([string]$Roots, [string]$Not) {
    $all = Get-CimInstance Win32_Process
    $tree = @($all | Where-Object { $_.Name -match $Roots -and $_.Name -notmatch $Not })
    $ids = [System.Collections.Generic.HashSet[uint32]]::new()
    foreach ($process in $tree) { [void]$ids.Add($process.ProcessId) }
    do {
        $found = 0
        foreach ($process in $all) {
            if ($ids.Contains($process.ParentProcessId) -and $process.ProcessId -ne 0) {
                if ($ids.Add($process.ProcessId)) { $found++ }
            }
        }
    } while ($found -gt 0)
    return , $ids
}

function Measure-Tree($Ids) {
    $cores = [Environment]::ProcessorCount
    $rows = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process |
        Where-Object { $Ids.Contains([uint32]$_.IDProcess) -and $_.Name -ne "_Total" }
    [pscustomobject]@{
        Processes = @($rows).Count
        MB        = [math]::Round(($rows | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB)
        CPU       = [math]::Round(($rows | Measure-Object PercentProcessorTime -Sum).Sum / $cores, 1)
    }
}

function Get-Middle($Values) { ($Values | Sort-Object)[[math]::Floor(@($Values).Count / 2)] }

$apps = @(
    @{ Name = "Stremio"; Roots = "^stremio"; Not = "^stremio-zen" }
    @{ Name = "Stremio Zen"; Roots = "^stremio-zen"; Not = "^$" }
)

$results = foreach ($app in $apps) {
    $ids = Get-Tree $app.Roots $app.Not
    if ($ids.Count -eq 0) {
        Write-Host "$($app.Name) isn't running."
        continue
    }
    $looks = for ($i = 0; $i -lt $Looks; $i++) {
        if ($i) { Start-Sleep 2 }
        Measure-Tree $ids
    }
    [pscustomobject]@{
        When      = Get-Date -Format "yyyy-MM-dd HH:mm"
        App       = $app.Name
        Doing     = $Doing
        Processes = Get-Middle $looks.Processes
        MB        = Get-Middle $looks.MB
        "CPU %"   = Get-Middle $looks.CPU
    }
}

if ($results) {
    $results | Format-Table -AutoSize
    $folder = Join-Path $PSScriptRoot "..\target"
    New-Item -ItemType Directory -Force $folder | Out-Null
    $results | Export-Csv (Join-Path $folder "measurements.csv") -Append -NoTypeInformation
}
