# Simulate sign-in with a disposable timetable. No startup registration is written.
param([ValidateRange(0, 600)][int]$IdleSeconds = 0)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/iced-windows.ps1"
$binary = (Resolve-Path (Join-Path $PSScriptRoot '../../target/release/dawkly-preview.exe')).Path
Get-FileHash -LiteralPath $binary
$fixture = node "$PSScriptRoot/windows-fixture.mjs" --tray | ConvertFrom-Json
if ($LASTEXITCODE -or !$fixture.workspace) { throw 'Could not create startup fixture.' }
$launch = @('--workspace-dir', ('"' + $fixture.workspace + '"'))
$automatic = $launch + '--autostart'

function Wait-PreviewState($Process, [bool]$Tray, [bool]$Timetable) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($Process.HasExited) { throw 'Preview exited unexpectedly.' }
        $hasTray = [PreviewWindow]::FindTray($Process.Id) -ne [IntPtr]::Zero
        $frame = [PreviewWindow]::FindFrame($Process.Id)
        if ($hasTray -eq $Tray -and ($frame -ne [IntPtr]::Zero) -eq $Timetable) { return $frame }
        Start-Sleep -Milliseconds 50
    } while ($timer.ElapsedMilliseconds -lt 5000)
    throw "Unexpected startup state. Tray receiver $hasTray, frame handle $frame."
}

function Invoke-SecondLaunch($Arguments) {
    $second = Start-Process -FilePath $binary -ArgumentList $Arguments -PassThru
    try {
        if (!$second.WaitForExit(5000) -or $second.ExitCode -ne 0) { throw 'Second launch failed.' }
    } finally {
        if (!$second.HasExited) { Stop-Process -InputObject $second }
        $second.Dispose()
    }
}

$owner = Start-Process -FilePath $binary -ArgumentList $automatic -PassThru
try {
    $null = Wait-PreviewState $owner $true $false
    Invoke-SecondLaunch $automatic
    Start-Sleep -Milliseconds 1000
    $null = Wait-PreviewState $owner $true $false
    if ($IdleSeconds) {
        Start-Sleep -Seconds 15
        $csv = Join-Path $fixture.root 'tray.csv'
        & "$PSScriptRoot/windows-observe.ps1" -RootPid $owner.Id -OutputCsv $csv -Seconds $IdleSeconds
        $null = Wait-PreviewState $owner $true $false
    }
    Invoke-SecondLaunch $launch
    $frame = Wait-PreviewState $owner $true $true
    [void][PreviewWindow]::PostMessage($frame, 16, 0, 0)
    $null = Wait-PreviewState $owner $true $false
    'Passed tray startup, repeated sign-in, manual activation and close back to tray.'
} finally {
    if (!$owner.HasExited) { Stop-Process -InputObject $owner; $owner.WaitForExit() }
    $owner.Dispose()
}

$fallback = Start-Process -FilePath $binary -ArgumentList ($automatic + '--no-tray') -PassThru
try {
    $frame = Wait-PreviewState $fallback $false $true
    [void][PreviewWindow]::PostMessage($frame, 16, 0, 0)
    if (!$fallback.WaitForExit(5000) -or $fallback.ExitCode -ne 0) { throw 'No-tray exit failed.' }
    'Passed no-tray startup fallback and exit.'
} finally {
    if (!$fallback.HasExited) { Stop-Process -InputObject $fallback }
    $fallback.Dispose()
}
