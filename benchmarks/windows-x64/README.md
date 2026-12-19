# Taskplay x64 release comparison

The C# build came from master at 9f19627, compiled with Visual Studio MSBuild 17.14 in Release x64 for .NET Framework 4.7.2. The Rust build used the source committed as aac874f, Cargo 1.100.1, locked dependencies and the release profile. Both ran sequentially on Windows build 26300 with 12 logical processors. The existing settings enabled sync, a 500 ms poll, a 3 s post-click pause and both skips hidden while paused.

## How to read the measurements

- The active and idle files contain raw observations. Each workload ran twice per build in Rust, C#, C#, Rust order. After a three-second settling period each process contributed 16 snapshots spaced roughly a second apart. Means use all 32 steady snapshots per build and workload. Peak is the largest lifetime peak at the end of a steady window. Private bytes measure committed private memory. Working set includes shared resident pages.
- A Windows MediaPlayer published a synthetic system media transport session. The benchmark changed its reported state without decoding media or sending key presses. Both builds reported one icon while paused and three while playing. The active workload includes eight launches per build, alternating the first build in each pair. Startup is the median from before Start-Process to Explorer reporting all three icon rectangles. It includes process launch overhead. No caches were flushed. Idle startup rows use a different timer starting after launch and are excluded.
- In each idle run, six play/pause pairs followed steady sampling. The probe checked Shell_NotifyIconGetRect on process windows with a 10 ms sleep between attempts. The transition time starts immediately after setting the status and ends at the expected count. The probe checks additional IDs for recreated WinForms icons, which can increase C# measurement overhead. Timing depends on poll phase and scheduling. This measures skip visibility, not pixel rendering or key delivery.
- CPU percentages divide summed process CPU time deltas by summed elapsed steady time, on a one-core basis. Windows CPU time advanced in 15.625 ms steps. Cycle rates use QueryProcessCycleTime over the same intervals. Neither metric includes Explorer or the test driver. CPU frequency and background activity can affect results.
- Resource growth compares the final and initial steady snapshots, or the last paused snapshot after six pairs against the last steady snapshot. Changes are averaged across two processes. Short tests cannot prove leaks or predict garbage collection. The driver terminated its own processes after sampling. Normal exit, Explorer restart, user sign-in and long-duration reliability were outside these tests.
- Sizes exclude PDBs, installers and machine-wide runtimes. C# ships the EXE, MetroFramework.dll and EXE.config. Rust ships one EXE. Package totals include build dependencies and transitive entries in project.assets.json or Cargo.lock, excluding Taskplay. These inventories differ by ecosystem. Source counts exclude blank and //-only lines, include the six C# compile inputs and all Rust sources, tests and build.rs. File length is a maintenance indicator, not cyclomatic complexity.
- All percentage changes use 100 × (Rust / C# − 1). A zero C# baseline has no defined percentage change.

## Raw columns

In startup rows idx is startup timing in ms. In steady rows it is the sample index. In Playing or Paused rows it is the transition latency in ms. ms is elapsed time since launch, cpu is cumulative CPU ms, cycles is the cumulative process cycle count, and ws, private and peak are bytes. The other columns are counts. The comparison CSV uses MiB for steady memory and bytes for transition memory deltas.

## Executable SHA-256

- C# C680AFCDEFF74AF4B97F89E51F029F9DC7C6AB67C9275AD6529ECD6C6DC156DD
- Rust 397B8AFD74052B456E899531E91EB4172CE7BBFD00E869FB427EB1F3AD0BF9D6

## Follow-up endurance and functional checks

Both release hashes matched the builds above. For this run C# started first and both applications ran concurrently against the same silent media session. The probe recorded one row per process per second for six minutes. Seconds 1–60 held playing, 61–300 alternated paused and playing each second, and 301–360 held paused. All 720 icon observations matched expectations, including 240 alternating state changes per build. The final pause added one more state change. The probe queried the play ID and the expected latest pair of skip IDs, accounting for WinForms assigning new IDs. This checks expected registrations and cannot exclude unrelated stale icons.

See endurance.csv and endurance-summary.csv. The summary reports sampled maxima and first-to-last changes. Both endpoints differ in playback state. The cooldown column compares medians of seconds 351–360 and 301–310. An isolated dialog test overlapped part of the run. Each process was sampled separately. This workload tests resource retention rather than comparative CPU speed.

| Measure | C# first / maximum / last | Rust first / maximum / last |
| --- | --- | --- |
| Private MiB | 27.004 / 33.500 / 33.059 | 2.508 / 2.727 / 2.641 |
| Working set MiB | 44.203 / 49.656 / 47.797 | 17.902 / 18.215 / 18.070 |
| Handles | 347 / 905 / 428 | 200 / 206 / 201 |
| GDI objects | 22 / 598 / 13 | 28 / 28 / 28 |
| USER objects | 19 / 212 / 15 | 15 / 15 / 15 |
| Threads | 12 / 12 / 9 | 10 / 10 / 6 |

Rust private bytes and handle counts were flat by the cooldown median measure. C# GDI counts fell sharply at seconds 120, 153, 251 and 304. C# handles dropped from 626 to 323 at second 304 and then climbed to 428 by the end. This suggests periodic reclamation. The run cannot establish whether allocations grow without bound over many hours.

### Follow-up checks

- Explorer restarted once in the current session. Both builds had three registered icons before the restart, zero at the 4.16 s observation, and three at 5.35 s and all subsequent checks through 16.86 s.
- The Rust release received version 4 tray callback messages at its hidden window. The real media keys moved a muted Windows MediaPlayer playlist of silent WAV items from index 0 to 1 to 0. Pause and resume changed the actual player state and tray counts from 3 to 1 to 3. WM_CLOSE returned exit code 0. Physical tray clicks and the Exit menu item were outside this test.
- A second Rust release instance displayed the already-running dialog and registered zero icons. After dismissal it exited and the original remained running.
- An instrumented Rust debug copy opened Settings directly with separate registry paths for settings and a mock Run entry. Disabling sync disabled both timing inputs. Saving with Next disabled and Previous enabled left two icons without restarting. The mock Run entry matched the quoted executable path. Test keys were removed. Actual sign-in and automatic startup remain unverified.
- All 23 automated tests passed. The checks left the original startup settings unchanged.
