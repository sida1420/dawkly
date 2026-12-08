param([Parameter(Mandatory)][string]$Exe)

$ErrorActionPreference = 'Stop'
$exePath = (Resolve-Path -LiteralPath $Exe).Path
if (Get-Process -Name dawkly -ErrorAction SilentlyContinue) { throw 'Quit the running Dawkly instance first.' }
$fixtureScript = Join-Path $PSScriptRoot 'windows-fixture.mjs'
$identity = 'HKCU:\Software\Classes\AppUserModelId\com.dawly.timetable.Diagnostics'
if (Test-Path -LiteralPath $identity) { throw 'A Dawkly diagnostics notification identity already exists.' }
$cases = @(
    @{ Name = 'popup-only'; Switch = '--test-toast'; Result = 'scheduled_toast id=0 result=Ok\(\(\)\) default_sound=false' },
    @{ Name = 'popup-and-sound'; Switch = '--test-reminder'; Result = 'scheduled_toast id=0 result=Ok\(\(\)\) default_sound=true' },
    @{ Name = 'sound-only'; Switch = '--test-sound'; Result = 'scheduled_audio result=Ok\(\(\)\)' },
    @{ Name = 'no-tray'; Switch = '--no-tray'; Result = 'ready id=1' }
)

try {
    foreach ($case in $cases) {
        $fixture = node $fixtureScript | ConvertFrom-Json
        if ($LASTEXITCODE) { throw 'Could not prepare the disposable workspace.' }
        $database = Join-Path $fixture.workspace 'timetable.sqlite3'
        $seed = @'
const { DatabaseSync } = require('node:sqlite');
const db = new DatabaseSync(process.argv[1]);
const key = 'preferences';
const settings = JSON.parse(db.prepare('SELECT value FROM metadata WHERE key = ?').get(key).value);
settings.startupMode = 'tray';
db.prepare('UPDATE metadata SET value = ? WHERE key = ?').run(JSON.stringify(settings), key);
db.close();
'@
        node -e $seed $database
        if ($LASTEXITCODE) { throw 'Could not configure isolated startup preferences.' }
        $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $fixture.root 'WebView'
        $log = Join-Path $fixture.root ($case.Name + '.log')
        $arguments = @('--workspace-dir', ('"{0}"' -f $fixture.workspace), '--spike-log', ('"{0}"' -f $log), '--autostart', $case.Switch)
        $app = Start-Process -FilePath $exePath -ArgumentList $arguments -PassThru -WindowStyle Hidden
        try {
            $start = [Diagnostics.Stopwatch]::StartNew()
            do {
                if ($app.HasExited) { throw "Dawkly exited during $($case.Name)." }
                $observed = if (Test-Path -LiteralPath $log) { Get-Content -Raw -LiteralPath $log }
                if ($observed -match $case.Result) { break }
                Start-Sleep -Milliseconds 100
            } while ($start.Elapsed.TotalSeconds -lt 18)
            if ($observed -notmatch $case.Result) { throw "Failed $($case.Name). See $log." }
            if ($case.Name -ne 'no-tray' -and ($observed -notmatch 'startup_to_tray' -or $observed -match 'presentation_start')) {
                throw "Unexpected timetable presentation during $($case.Name). See $log."
            }
            if ($case.Name -eq 'sound-only' -and $observed -match 'scheduled_toast') { throw 'Sound-only showed a toast.' }
            "$($case.Name) passed ($log)"
        } finally {
            if (!$app.HasExited) { Stop-Process -InputObject $app; $app.WaitForExit() }
        }
    }
} finally {
    if (Test-Path -LiteralPath $identity) { Remove-Item -LiteralPath $identity }
}
