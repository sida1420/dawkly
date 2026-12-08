param(
    [Parameter(Mandatory)][int]$RootPid,
    [Parameter(Mandatory)][string]$OutputCsv,
    [ValidateRange(1, 600)][int]$Seconds = 600,
    [ValidateRange(1, 60)][int]$SampleEvery = 10
)

$ErrorActionPreference = 'Stop'
$root = Get-Process -Id $RootPid
if ($root.ProcessName -ne 'dawkly') { throw "PID $RootPid is not Dawkly." }
$started = $root.StartTime
$timer = [Diagnostics.Stopwatch]::StartNew()
$samples = [Collections.Generic.List[object]]::new()
$baselineCpu = @{}
$lastCpu = @{}

while ($true) {
    $root = Get-Process -Id $RootPid -ErrorAction Stop
    if ($root.StartTime -ne $started) { throw 'The test process was replaced during measurement.' }
    $elapsed = $timer.Elapsed.TotalSeconds
    $processes = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId
    $owned = [Collections.Generic.HashSet[int]]::new()
    [void]$owned.Add($RootPid)
    do {
        $count = $owned.Count
        foreach ($process in $processes) {
            if ($owned.Contains([int]$process.ParentProcessId)) { [void]$owned.Add([int]$process.ProcessId) }
        }
    } while ($owned.Count -gt $count)

    $current = @(Get-Process -Id @($owned) -ErrorAction SilentlyContinue)
    foreach ($process in $current) {
        try { $key = "$($process.Id):$($process.StartTime.Ticks)"; $cpu = $process.TotalProcessorTime.TotalSeconds }
        catch { continue }
        if (!$baselineCpu.ContainsKey($key)) {
            $baselineCpu[$key] = if ($samples.Count -eq 0) { $cpu } else { 0 }
        }
        $lastCpu[$key] = $cpu
    }
    $samples.Add([pscustomobject]@{
        elapsedSeconds = [Math]::Round($elapsed, 3)
        processCount = $current.Count
        privateBytes = ($current | Measure-Object PrivateMemorySize64 -Sum).Sum
        workingSetBytes = ($current | Measure-Object WorkingSet64 -Sum).Sum
    })
    if ($elapsed -ge $Seconds) { break }
    Start-Sleep -Milliseconds ([int](1000 * [Math]::Min($SampleEvery, $Seconds - $elapsed)))
}

$samples | Export-Csv -LiteralPath $OutputCsv -NoTypeInformation
$ordered = @($samples.privateBytes | Sort-Object)
$middle = [int][Math]::Floor($ordered.Count / 2)
$median = if ($ordered.Count % 2) { $ordered[$middle] } else { ($ordered[$middle] + $ordered[$middle - 1]) / 2 }
$totalCpu = 0.0
foreach ($key in $lastCpu.Keys) { $totalCpu += $lastCpu[$key] - $baselineCpu[$key] }
[pscustomobject]@{
    rootPid = $RootPid
    elapsedSeconds = $samples[-1].elapsedSeconds
    samples = $samples.Count
    medianPrivateMiB = [Math]::Round($median / 1MB, 2)
    averageMachineCpuPercent = [Math]::Round(100 * $totalCpu / $samples[-1].elapsedSeconds / [Environment]::ProcessorCount, 4)
    rawSamples = $OutputCsv
} | ConvertTo-Json -Compress
