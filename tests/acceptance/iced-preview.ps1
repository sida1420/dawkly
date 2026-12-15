# Run in a disposable Windows desktop session. Only the new --demo process is controlled.
param([string]$Exe = (Join-Path $PSScriptRoot '../../target/release/dawkly-preview.exe'))
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$binary = (Resolve-Path -LiteralPath $Exe).Path
if ([IO.Path]::GetFileName($binary) -ne 'dawkly-preview.exe') { throw 'Expected the native preview executable.' }
Get-FileHash -LiteralPath $binary
$proc = Start-Process -FilePath $binary -ArgumentList '--demo','--no-tray' -PassThru
function Find-PreviewButton([string]$Name) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $proc.Refresh()
        if ($proc.HasExited) { throw "Preview exited with code $($proc.ExitCode)" }
        if ($proc.MainWindowHandle -ne [IntPtr]::Zero) {
            $root = [Windows.Automation.AutomationElement]::FromHandle($proc.MainWindowHandle)
            $condition = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$Name)
            $control = $root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
            if ($control -and $control.Current.ProcessId -eq $proc.Id) {
                return $control.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
            }
        }
        Start-Sleep -Milliseconds 80
    } while ($timer.ElapsedMilliseconds -lt 6000)
    throw "Missing preview caption button $Name"
}
try {
    (Find-PreviewButton 'Maximize').Invoke()
    (Find-PreviewButton 'Restore').Invoke()
    $null = Find-PreviewButton 'Maximize'
    (Find-PreviewButton 'Minimize').Invoke()
    Start-Sleep -Milliseconds 500
    $root = [Windows.Automation.AutomationElement]::FromHandle($proc.MainWindowHandle)
    $pattern = $root.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern)
    if ($pattern.Current.WindowVisualState -ne [Windows.Automation.WindowVisualState]::Minimized) { throw 'Minimize failed' }
    $pattern.SetWindowVisualState([Windows.Automation.WindowVisualState]::Normal)
    (Find-PreviewButton 'Close').Invoke()
    if (!$proc.WaitForExit(5000) -or $proc.ExitCode -ne 0) { throw 'Closing a no-tray preview failed' }
    Write-Output 'Passed native caption and no-tray exit checks.'
} finally {
    if (!$proc.HasExited) { Stop-Process -InputObject $proc }
    $proc.Dispose()
}
