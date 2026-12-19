# Windows playback fixtures

Use an interactive x64 Windows desktop with Visual Studio Build Tools (Roslyn and MSBuild), the .NET Framework 4.7.2 targeting pack and Windows SDK 17763 or newer installed at their standard locations. Run from the repository root in PowerShell.

```powershell
.\tests\fixtures\build.ps1
cargo test --locked live_sources -- --ignored --nocapture
```

The build writes two executables under `target\bench\sources` and two minutes of silent PCM to `target\bench\silence.wav`. The ignored test starts both muted players, verifies independent controls and optional handoff, then shuts them down. Run one test at a time on a desktop without other copies of these fixtures.

For a manual check, first close any old fixture processes and remove stale fixture command and status files. Use a dedicated test desktop or close unrelated players. Windows may change which session receives global media keys when players start. The fixture itself never sends global keys or commands to unrelated players.

```powershell
$d = (Resolve-Path target/bench/sources).Path
$players = @()
try {
    foreach ($name in 'Alpha','Beta') {
        $players += Start-Process -FilePath "$d\$name.exe" -WindowStyle Hidden -PassThru
    }
    Start-Sleep -Seconds 3
    & "$d\Alpha.exe" probe
    Set-Content "$d\Beta.cmd" next -Encoding Ascii
    Start-Sleep -Seconds 1
    Get-Content "$d\Beta.status"
} finally {
    foreach ($p in $players) {
        if (!$p.HasExited) {
            Set-Content "$d\$($p.ProcessName).cmd" stop -Encoding Ascii
            if (!$p.WaitForExit(3000)) { $p.Kill() }
        }
    }
}
```

Expect `TaskplayFixture.Alpha` playing and `TaskplayFixture.Beta` paused. The probe prints only `other` for unrelated sessions. Each playlist loops over three items. Status files contain the state and zero-based index, such as `Playing 0`. Errors go to `Alpha.error` or `Beta.error`. Send one command at a time and wait for the file to be consumed before sending another. Supported commands are `play`, `pause`, `previous`, `next` and `stop`. Players exit automatically after 15 minutes.
