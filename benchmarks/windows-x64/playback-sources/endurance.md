# Source-switching endurance check

The reviewed x64 release ran for 656.9 seconds in a single process, including cooldown. Its SHA-256 was `223734583CCCD9948412FAC90E478B9E8D88EB0A08DD2915FBF36EBABB6D16BD`. This supersedes the earlier 4.1 binary for the endurance check. The original [launch comparison](README.md) used the earlier build.

## Workload

Each of 60 rounds started two fresh [muted players](../../../tests/fixtures/README.md), posted 12 left-click callbacks for tray icon 4 at least 250 ms apart and removed the players one at a time. The first player removed alternated between rounds. The test waited for Windows to report two, one and zero fixture sessions. Other media sessions could remain present. The final measurement in each round came at least 1.3 s after both fixtures disappeared.

Playback sync and source metadata were enabled at a 500 ms poll interval. Handoff was off. The harness verified that Alpha was playing and Beta paused at the end of each switching sequence. The separate live integration test also checked targeted commands, handoff on and off, metadata updates and automatic fallback on closure.

All 120 fixture lifecycles completed. Across 720 switch callbacks, Explorer reported two icons 540 times and four icons 180 times. Every round showed both counts. Icon counts verify visible changes, but do not identify every selected session. Taskplay exited with code 0 after the final 60 samples.

## Process resources

The [970 samples](churn.csv) include ten initial readings, 15 per round and 60 during cooldown. See the [block medians and sampled peaks](churn-summary.csv). The matched comparison uses one observation after removing both players in each round.

| Metric | Rounds 1–10 | Rounds 51–60 | Last 10 cooldown samples | Peak |
| --- | ---: | ---: | ---: | ---: |
| Private memory (MiB) | 3.69 | 5.87 | 6.01 | 6.06 |
| Working set (MiB) | 20.10 | 22.14 | 22.06 | 22.23 |
| Handles | 254.5 | 272 | 259.5 | 290 |
| Threads | 14.5 | 15 | 13.5 | 18 |
| GDI objects | 34 | 34 | 34 | 34 |
| USER objects | 21 | 22 | 20.5 | 25 |

Handles and threads peaked early and their medians held at 272 and 15 in each of the last three ten-round blocks. Private memory kept growing during session turnover, with little recovery over the final minute. Committed private bytes alone cannot distinguish cached allocations from a leak.

## Isolating memory growth

The diagnostic runs started fresh pairs of muted players, then closed both without sending switch commands. Each pair ran for at least 1.45 s before shutdown. Each process was measured again at least 650 ms after both exited. Rates below are least-squares slopes of private bytes against round number using those post-removal readings, in KiB per pair. These are separate runs with different timing from the release stress test.

The [70-round comparison](windows-diagnostics.csv) ran the 4.0 release alongside four debug watcher processes without tray windows. The watchers polled every 250 ms. All four observed both players in every round. The 4.0 release grew by 48.49 KiB per round. The full watcher grew by 53.01, disabling title events gave 49.17, disabling metadata gave 40.29, and resetting the manager when session count dropped gave 50.41. Disabling those paths did not eliminate growth. The 4.0 release and diagnostic workers have different build profiles and polling intervals, so small differences are inconclusive.

The [40-round control](os-check-diagnostics.csv) compared the full watcher with minimal debug programs using the same Windows Runtime bindings. The watcher observed both fixtures in all 40 rounds. No Taskplay logic ran in the first three controls.

| Variant | First 10 median private MiB | Last 10 median private MiB | KiB per round |
| --- | ---: | ---: | ---: |
| Initialize WinRT only | 1.141 | 1.086 | −1.47 |
| Acquire the media session manager once, then wait | 2.773 | 3.219 | +16.35 |
| Acquire the manager and list sessions every 250 ms | 2.740 | 3.109 | +15.32 |
| Full isolated watcher | 2.838 | 3.555 | +23.59 |

See the [diagnostic summary](diagnostic-summary.csv) for counts. Each control and watcher ran in its own process. The two diagnostic batches ran at different times and produced different absolute rates, so compare variants within a batch.

## Interpretation

Session turnover produced memory retention in the previous release and even in a process that only acquired the Windows media session manager. This is evidence of a shared effect, not proof that Windows accounts for every retained allocation. The full watcher showed additional growth in the control run. The measurements do not identify the retained allocations or prove whether growth is unbounded. No sustained accumulation of handles, threads or GUI objects appeared in the final half of the release run.

For follow-up, capture allocation traces over a multi-hour run with a fixed number of players and another with repeated session replacement. Track how much memory remains live after the media manager is released.
