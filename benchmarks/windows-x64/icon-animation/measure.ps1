<#
.SYNOPSIS
Compares the cost of two Taskplay builds while idle and while icons are clicked.

.DESCRIPTION
Runs the old build, the new build and the new build with "Animate icons" off,
then the same again in reverse order. Takes about three minutes. Clicks are posted
to Taskplay's own window, but they press the real media keys, so close your media
players first. Exit Taskplay before starting. Your settings are put back afterwards.

.EXAMPLE
.\measure.ps1 -Old old\Taskplay.exe -New target\release\Taskplay.exe -Out results
#>
param(
    [Parameter(Mandatory)] [string] $Old,
    [Parameter(Mandatory)] [string] $New,
    [string] $Out = '.',
    [int] $Clicks = 12,
    [int] $GapMs = 450
)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

public class Sample {
    public double Ms, AppCpuUs, ShellCpuUs, WorkingSet, Private;
    public int Gdi, User, Handles, Threads;
}

public static class Probe {
    [StructLayout(LayoutKind.Sequential)] struct IconId { public int Size; public IntPtr Window; public int Id; public Guid Guid; }
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string type, string title);
    [DllImport("user32")] static extern int GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32")] static extern bool PostMessageW(IntPtr window, int message, IntPtr w, IntPtr l);
    [DllImport("user32")] static extern int GetGuiResources(IntPtr process, int kind);
    [DllImport("user32")] static extern bool SystemParametersInfoW(int action, int number, out int value, int flags);
    [DllImport("shell32")] static extern int Shell_NotifyIconGetRect(ref IconId id, out Rect rect);
    [DllImport("kernel32")] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    [DllImport("kernel32")] static extern bool QueryThreadCycleTime(IntPtr thread, out ulong cycles);
    [DllImport("kernel32")] static extern IntPtr GetCurrentThread();

    static readonly double CyclesPerUs = Calibrate();
    static double Calibrate() {
        ulong before, after;
        double best = 0;
        for (int i = 0; i < 5; i++) { // the fastest pass is the least interrupted
            QueryThreadCycleTime(GetCurrentThread(), out before);
            var clock = Stopwatch.StartNew();
            while (clock.ElapsedMilliseconds < 40) { }
            QueryThreadCycleTime(GetCurrentThread(), out after);
            best = Math.Max(best, (after - before) / clock.Elapsed.TotalMilliseconds / 1000);
        }
        return best;
    }

    public static bool AnimationEffects() { int on; SystemParametersInfoW(0x1042, 0, out on, 0); return on != 0; }
    static IntPtr App() { return FindWindowW("TaskplayTrayWindow", null); }
    public static Process Shell() {
        int id; var tray = FindWindowW("Shell_TrayWnd", null);
        if (tray == IntPtr.Zero) throw new Exception("There is no taskbar in this session.");
        GetWindowThreadProcessId(tray, out id); return Process.GetProcessById(id);
    }
    public static bool IconRect(int icon, out Rect rect) {
        var id = new IconId { Size = Marshal.SizeOf(typeof(IconId)), Window = App(), Id = icon };
        return Shell_NotifyIconGetRect(ref id, out rect) == 0;
    }
    public static double WaitForIcons(Stopwatch clock) {
        Rect rect;
        while (App() == IntPtr.Zero || !IconRect(1, out rect) || !IconRect(2, out rect) || !IconRect(3, out rect)) {
            if (clock.ElapsedMilliseconds > 20000) throw new Exception("The tray icons did not appear.");
            Thread.Sleep(5);
        }
        return clock.Elapsed.TotalMilliseconds;
    }
    // Icons in the overflow menu all report the position of the ^ button.
    public static bool OnTaskbar() { Rect a, b; return IconRect(2, out a) && IconRect(3, out b) && a.Left != b.Left; }
    public static void Click(int icon) { PostMessageW(App(), 0x8001, IntPtr.Zero, (IntPtr)(icon << 16 | 0x0202)); }

    // Clicks `icon` (0 for none) and returns the CPU time used meanwhile.
    public static Sample Run(Process app, Process shell, int icon, int clicks, int gap) {
        ulong a0, a1, s0, s1;
        QueryProcessCycleTime(app.Handle, out a0); QueryProcessCycleTime(shell.Handle, out s0);
        var clock = Stopwatch.StartNew();
        for (int i = 0; i < clicks; i++) { if (icon != 0) Click(icon); Thread.Sleep(gap); }
        double ms = clock.Elapsed.TotalMilliseconds;
        QueryProcessCycleTime(app.Handle, out a1); QueryProcessCycleTime(shell.Handle, out s1);
        app.Refresh();
        return new Sample { Ms = ms, AppCpuUs = (a1 - a0) / CyclesPerUs, ShellCpuUs = (s1 - s0) / CyclesPerUs,
            WorkingSet = app.WorkingSet64 / 1048576.0, Private = app.PrivateMemorySize64 / 1048576.0,
            Gdi = GetGuiResources(app.Handle, 0), User = GetGuiResources(app.Handle, 1),
            Handles = app.HandleCount, Threads = app.Threads.Count };
    }
}
'@

if (Get-Process Taskplay -ErrorAction SilentlyContinue) { throw 'Exit Taskplay first.' }
if (-not [Probe]::AnimationEffects()) { throw "Turn on Windows' Animation effects setting first." }
$key = 'HKCU:\SOFTWARE\Taskplay'
if (-not (Test-Path $key)) { New-Item $key | Out-Null }
$saved = (Get-ItemProperty $key).AnimateIcons
$shell = [Probe]::Shell()
$builds = @(
    @{ Name = 'old'; Path = $Old; Animate = 1 },
    @{ Name = 'new'; Path = $New; Animate = 1 },
    @{ Name = 'new, animations off'; Path = $New; Animate = 0 }
)
$steps = @(@{ Name = 'idle'; Icon = 0 }, @{ Name = 'next'; Icon = 3 }, @{ Name = 'play/pause'; Icon = 2 }, @{ Name = 'idle after'; Icon = 0 })

$rows = try {
    foreach ($run in 1, 2) {
        foreach ($build in $(if ($run -eq 1) { $builds } else { $builds[2..0] })) {
            Set-ItemProperty $key AnimateIcons $build.Animate -Type DWord
            $clock = [Diagnostics.Stopwatch]::StartNew()
            $app = Start-Process (Resolve-Path $build.Path) -PassThru
            try {
                $launch = [Probe]::WaitForIcons($clock)
                Start-Sleep -Milliseconds 2500
                if (-not [Probe]::OnTaskbar()) { Write-Warning "$($build.Name): the icons are in the overflow menu, where Windows doesn't draw them." }
                foreach ($step in $steps) {
                    $s = [Probe]::Run($app, $shell, $step.Icon, $Clicks, $GapMs)
                    [pscustomobject]@{
                        build = $build.Name; run = $run; step = $step.Name; launch_ms = [math]::Round($launch, 1)
                        clicks = $(if ($step.Icon) { $Clicks } else { 0 }); ms = [math]::Round($s.Ms)
                        app_cpu_us = [math]::Round($s.AppCpuUs); shell_cpu_us = [math]::Round($s.ShellCpuUs)
                        working_set_mib = [math]::Round($s.WorkingSet, 2); private_mib = [math]::Round($s.Private, 2)
                        gdi = $s.Gdi; user = $s.User; handles = $s.Handles; threads = $s.Threads
                    }
                    Start-Sleep -Milliseconds 500
                }
            } finally {
                $app | Stop-Process
                $app.WaitForExit()
            }
        }
    }
} finally {
    if ($null -eq $saved) { Remove-ItemProperty $key AnimateIcons -ErrorAction SilentlyContinue }
    else { Set-ItemProperty $key AnimateIcons $saved -Type DWord }
}
New-Item $Out -ItemType Directory -Force | Out-Null
$rows | Export-Csv (Join-Path $Out 'samples.csv') -NoTypeInformation
$rows | Format-Table -AutoSize | Out-String -Width 220
