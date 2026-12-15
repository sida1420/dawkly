# Windows-only benchmark for the checked-in demo.
# Confirm a new timetable has painted, then require a fresh Home or End response.
# The start signal is the tray-icon 0.21 window callback, not a physical Shell click.
$ErrorActionPreference="Stop"
. "$PSScriptRoot/iced-windows.ps1"
$binary = (Resolve-Path (Join-Path $PSScriptRoot '../../target/release/dawkly-preview.exe')).Path
Get-FileHash -LiteralPath $binary
$probe=[Drawing.Bitmap]::new(2200,1560)
$graphics=[Drawing.Graphics]::FromImage($probe)
$watch=[Diagnostics.Stopwatch]::StartNew()
$p=Start-Process -FilePath $binary -ArgumentList '--demo' -PassThru

# Read the sample card from this HWND. A desktop pixel
# probe can instead read whichever unrelated window happens to cover it.
function Test-PreviewPaint([IntPtr]$Handle) {
    $rect = [Drawing.Rectangle]::Empty
    if (![PreviewWindow]::GetWindowRect($Handle, [ref]$rect)) { return $false }
    $x = [int](($rect.Width - $rect.X) * 0.119)
    $y = [int](($rect.Height - $rect.Y) * 0.43)
    $dc = $graphics.GetHdc()
    try {
        $paint = [PreviewWindow]::PrintWindow($Handle, $dc, 2)
    } finally {
        $graphics.ReleaseHdc($dc)
    }
    if ($paint) {
        foreach ($offset in 0,9,18,27,36,45,54) {
            $pixel = $probe.GetPixel($x,($y+$offset))
            if ($pixel.G -gt ($pixel.R + 7)) { return $true }
        }
    }
    return $false
}
function Get-PreviewReady {
 $graphics.Clear([Drawing.Color]::Black)
 do {
    $p.Refresh()
    if($p.HasExited){throw 'Test process exited early'}
    $h=[PreviewWindow]::FindFrame($p.Id)
    if($h -ne 0 -and (Test-PreviewPaint $h)){return $h}
    Start-Sleep -Milliseconds 12
 }while($watch.ElapsedMilliseconds -lt 5000)
 throw "Timeout waiting for painted demo $h"
}
function Send-PreviewKey([int]$KeyCode, [int]$Scan, [string]$ExpectedSuffix) {
    if ($root.Current.ProcessId -ne $p.Id) { throw 'Wrong window' }
    $before = $root.Current.Name
    if (![PreviewWindow]::PostMessage($h,256,$KeyCode,$Scan) -or
        ![PreviewWindow]::PostMessage($h,257,$KeyCode,($Scan -bor 0xc0000000))) {
        throw "Failed to post key $KeyCode on cycle $n"
    }
    $timeout = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 12
        $after = $root.Current.Name
        if ($after -ne $before -and $after.EndsWith($ExpectedSuffix)) { return }
    } while ($timeout.ElapsedMilliseconds -lt 3000)
    throw "No response to key $KeyCode on cycle $n. Expected '$ExpectedSuffix', got '$after'"
}

function Measure-Iced($state) {
 $p.Refresh()
 $ws=(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)").WorkingSetPrivate
 "$state WorkingSet=$($p.WorkingSet64) PrivateCommit=$($p.PrivateMemorySize64) PrivateWS=$ws"
}

# PrintWindow returns device pixels. Read the frame bounds in the same units.
$previousDpi = [PreviewWindow]::SetThreadDpiAwarenessContext([IntPtr](-4))
try {
 $h=Get-PreviewReady
 "initial launch to color $($watch.ElapsedMilliseconds)"
 $tray=[PreviewWindow]::FindTray($p.Id)
 if(!$tray.ToInt64()){throw 'no tray'}
 Measure-Iced visible
 $times=@(); $acks=@()
 for ($n=1;$n -le 30;$n++) {
   [void][PreviewWindow]::PostMessage($h,16,0,0)
   $timeout=[Diagnostics.Stopwatch]::StartNew()
   while([PreviewWindow]::IsWindow($h) -and $timeout.ElapsedMilliseconds -lt 4000){Start-Sleep -Milliseconds 15}
   if ([PreviewWindow]::IsWindow($h)){throw "close failed $n"}
   Start-Sleep -Milliseconds 115
   if($n -in @(1,15,30)){
    Start-Sleep -Milliseconds 1300
    Measure-Iced "tray $n"
   }
   $watch.Restart()
   [void][PreviewWindow]::PostMessage($tray,6002,1,514)
   $h=Get-PreviewReady
   $times+=$watch.ElapsedMilliseconds
   $root=[Windows.Automation.AutomationElement]::FromHandle($h)
   if ($n % 2 -eq 1) {
       Send-PreviewKey 36 0x01470001 'Deep study · 08:30 - 10:30'
   } else {
       Send-PreviewKey 35 0x014f0001 'Weekly review · 16:00 - 17:00'
   }
   $acks+=$watch.ElapsedMilliseconds
   if($n -in @(15,30)){Measure-Iced "visible $n"}
 }
 # Outside the timed sequence, verify editor entry and focus returning on Escape.
 $selected = $root.Current.Name
 Send-PreviewKey 113 0x003c0001 'Edit time'
 Send-PreviewKey 27 0x00010001 $selected
 Send-PreviewKey 13 0x001c0001 'Edit block'
 Send-PreviewKey 27 0x00010001 $selected
 $a=@($acks|Sort-Object)
 "Home/End ack n=$($acks.Length) p50 $($a[14]) p90 $($a[26]) max $($a[-1])"
 $s=@($times | Sort-Object)
 "count $($times.Count) p50 $($s[14]) p90 $($s[26]) max $($s[-1]) $($times -join ',')"
} finally {
    if ($previousDpi -ne [IntPtr]::Zero) { [void][PreviewWindow]::SetThreadDpiAwarenessContext($previousDpi) }
    # Only this disposable demo is owned by this test.
    if (!$p.HasExited) { Stop-Process -InputObject $p }
    $p.Dispose()
    $graphics.Dispose()
    $probe.Dispose()
}
