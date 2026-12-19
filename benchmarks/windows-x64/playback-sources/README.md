# Playback source switching on Windows x64

Rust 4.0.0 at `288fe93` was compared with the 4.1.0 source-switching build on the same desktop. Both were locked x64 release builds. The feature adds about 1.37 MiB of resident memory and 48 KiB on disk. Median startup increased by 3 ms. These differences describe this workload only.

| Measure | 4.0.0 | 4.1.0 | Change |
| --- | ---: | ---: | ---: |
| Median launch to all expected tray icons | 202.29 ms | 205.30 ms | +1.49% |
| Working set | 18.00 MiB | 19.38 MiB | +7.62% |
| Private memory | 2.62 MiB | 3.12 MiB | +18.85% |
| Process handles | 206.98 | 233.64 | +12.88% |
| Process threads | 10.83 | 13.69 | +26.37% |
| GDI objects | 28 | 34 | +21.43% |
| Million CPU cycles per second | 1.64 | 1.51 | −8.33% |
| Executable | 367.5 KiB | 415.5 KiB | +13.06% |

## Protocol and limitations

- One desktop, 500 ms polling, skip buttons hidden while paused, automatic source mode and handoff off. Both [muted test players](../../../tests/fixtures/README.md) ran alongside two other Windows media sessions. Alpha played while Beta stayed paused. Other session identities and titles were excluded from the data.
- The [first batch](launch-and-steady.csv) alternated launch order for eight pairs starting with 4.1. A [repeat](repeat.csv) reversed the initial order for two more pairs. Each pair ran one build at a time. No cache flushing. Startup measured elapsed time before launching to Explorer reporting three icons for 4.0 or four for 4.1. The common_ms column marks three or more icons. The icons column records the initial ready count.
- In each batch the first two launches per version also had a 2.5 s settling period and 21 snapshots about one second apart. For other launches only the startup row was recorded. Each version has ten startup measurements and four steady windows. Use the median of the ten ready_ms values for startup. For memory and resources take the median of the four window means. Raw ws, private and peak are bytes.
- The first 4.0 window averaged 23.18 MiB and 4.89 million cycles/s, above its other three windows (17.97–18.03 MiB and 1.22–1.74 million cycles/s). This prompted the reverse-order repeat. All trials were retained. Cycle rates use the median of per-window cycle deltas divided by elapsed time. Windows CPU time was often unchanged for an entire window. The variation is too large to conclude that the feature improved CPU use.
- The application still starts one playback watcher. Total process threads include Windows and runtime workers. The extra observed threads and handles warrant monitoring in longer use. These samples do not establish long-term stability.
- [All metrics](comparison.csv) use 100 × (new / old − 1). A zero denominator is undefined.

## Functional checks

- The opt-in live Windows test used two independent muted MediaPlayer playlists. Selecting paused Beta left Alpha playing. Play, Next, Previous and Pause targeted Beta. Track metadata updated, and disabling metadata cleared the title. Enabling handoff transferred playback from Alpha to Beta. Switching back to Automatic, cycling and removing the selected source worked.
- Eight simulated left-click tray callbacks on the release switch icon changed the tray between two and four icons as sources cycled. Alpha remained playing and Beta remained paused. This checks the callback path. Physical pointer input and the right-click picker were not exercised end to end.
- An isolated settings build confirmed handoff was unchecked, the dependent controls disabled with switching, and Cancel preserved the defaults. The normal settings key also had handoff disabled.

## Follow-up after review

See the [endurance and memory investigation](endurance.md) for the reviewed build at d4a2dea, including 720 switch requests and two follow-up control experiments.

## Executable SHA-256

- 4.0.0 `397B8AFD74052B456E899531E91EB4172CE7BBFD00E869FB427EB1F3AD0BF9D6`
- 4.1.0 `E691B3D57C81D862D3CF51C81ABDF47E57034E727EFEA209406D8E97DA99F3E6`
