# Measures memory and CPU of a running process, once per second.
# Usage: powershell -File scripts\measure.ps1 -Process seetun-live -Seconds 60
# PrivateMB is private bytes, WorkingSetMB the whole working set, PrivateWSMB the
# private part of the working set (the number used for the 50 MB goal) and
# GpuMB the dedicated video memory of the process.
param(
    [Parameter(Mandatory = $true)][string]$Process,
    [int]$Seconds = 30,
    [int]$Interval = 1
)
$cores = [Environment]::ProcessorCount
$mb = 1MB
$rows = @()
$prevCpu = $null
$prevTime = $null
$clock = [Diagnostics.Stopwatch]::StartNew()
$i = 0
while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
    $i = [int]$clock.Elapsed.TotalSeconds
    $procs = @(Get-Process -Name $Process -ErrorAction SilentlyContinue)
    if ($procs.Count -eq 0) { Write-Host "process $Process not found"; exit 2 }
    $private = ($procs | Measure-Object PrivateMemorySize64 -Sum).Sum / $mb
    $ws = ($procs | Measure-Object WorkingSet64 -Sum).Sum / $mb
    $privateWs = 0
    try {
        $c = Get-Counter "\Process V2($Process*)\Working Set - Private" -ErrorAction Stop
        $privateWs = ($c.CounterSamples | Measure-Object CookedValue -Sum).Sum / $mb
    } catch {}
    $gpu = 0
    foreach ($p in $procs) {
        try {
            $g = Get-Counter "\GPU Process Memory(pid_$($p.Id)*)\Dedicated Usage" -ErrorAction Stop
            $gpu += ($g.CounterSamples | Measure-Object CookedValue -Sum).Sum / $mb
        } catch {}
    }
    $cpuTotal = ($procs | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum
    $now = Get-Date
    $cpu = 0
    if ($prevTime) { $cpu = 100 * ($cpuTotal - $prevCpu) / (($now - $prevTime).TotalSeconds * $cores) }
    $prevCpu = $cpuTotal
    $prevTime = $now
    $row = [pscustomobject]@{
        PrivateMB   = [math]::Round($private, 1)
        WorkingSetMB = [math]::Round($ws, 1)
        PrivateWSMB = [math]::Round($privateWs, 1)
        GpuMB       = [math]::Round($gpu, 1)
        CpuPct      = [math]::Round($cpu, 2)
    }
    $rows += $row
    Write-Host ("{0,4}s  private {1,7} MB  ws {2,7} MB  privateWS {3,7} MB  gpu {4,7} MB  cpu {5,6} %" -f ($i), $row.PrivateMB, $row.WorkingSetMB, $row.PrivateWSMB, $row.GpuMB, $row.CpuPct)
    Start-Sleep -Seconds $Interval
}
$avg = { param($n) [math]::Round(($rows | Measure-Object $n -Average).Average, 1) }
$max = { param($n) [math]::Round(($rows | Measure-Object $n -Maximum).Maximum, 1) }
Write-Host ("SUMMARY {0}: private avg {1} max {2} | privateWS avg {3} max {4} | ws avg {5} max {6} | gpu avg {7} max {8} | cpu avg {9} %" -f $Process,
    (& $avg 'PrivateMB'), (& $max 'PrivateMB'), (& $avg 'PrivateWSMB'), (& $max 'PrivateWSMB'),
    (& $avg 'WorkingSetMB'), (& $max 'WorkingSetMB'), (& $avg 'GpuMB'), (& $max 'GpuMB'), (& $avg 'CpuPct'))
