# Icon animations on Windows x64

Taskplay 4.1.0 at `6c1c499` was compared with the build that adds icon animations. The animations cost nothing measurable while idle. Each animated click uses 12 to 20 ms of processor time in total, up from 1 to 4 ms, spread over about a quarter of a second. Explorer does most of that work.

Processor time per click, in milliseconds, with the idle rate subtracted:

| Click | Process | 4.1.0 | Animated | Animations off |
| --- | --- | ---: | ---: | ---: |
| Next, Server 2025 | Taskplay | 0.2 | 4.1 | 0.2 |
| | Explorer | 0.6 | 15.4 | 0.3 |
| Play/Pause, Server 2025 | Taskplay | 0.4 | 3.0 | 0.4 |
| | Explorer | 3.5 | 12.1 | 3.1 |
| Next, Server 2022 | Taskplay | 0.2 | 3.9 | 0.2 |
| | Explorer | 1.1 | 11.3 | 1.1 |
| Play/Pause, Server 2022 | Taskplay | 0.2 | 2.8 | 0.3 |
| | Explorer | 2.9 | 9.1 | 3.4 |

| Server 2025 | 4.1.0 | Animated |
| --- | ---: | ---: |
| Taskplay while idle, share of one core | 0.024% | 0.023% |
| Working set | 17.87 MiB | 17.89 MiB |
| Private memory | 2.50 MiB | 2.51 MiB |
| GDI / USER objects / handles | 34 / 16 / 193 | 34 / 16 / 193 |
| Executable | 417.0 KiB | 429.5 KiB |

GDI, USER and handle counts were the same before and after the 24 clicks in every run.

## Protocol and limitations

- [measure.ps1](measure.ps1) ran on two GitHub-hosted virtual machines with four logical processors at 100% scaling: Windows Server [2025](server-2025.csv) (build 26100, the Windows 11 taskbar) and [2022](server-2022.csv) (build 20348, the Windows 10 taskbar). Physical PCs, higher scaling and Windows 11 itself were not measured. Run the script on your own PC for figures that apply to it.
- Each build ran twice, in the order old, new, new with animations off, then reversed. Each step lasted about 5.4 s. The click steps posted 12 clicks 450 ms apart to Taskplay's window. The icons were on the taskbar, because Windows doesn't draw icons in the overflow menu.
- Processor time comes from QueryProcessCycleTime, converted with a calibration loop. Explorer's figure includes anything else it did during the step. The two runs agreed within 0.4 ms per click for Taskplay and 1.1 ms for Explorer.
- launch_ms is the time until three icons were registered. With two launches per build, the first of which was slower because nothing was cached, it shows no difference either way.
- No media player was running. An animated click updates the icon at once, then eight more times for a slide or six for a morph, 30 ms apart.

## Functional checks

- Screen captures on both systems showed a new image about every 32 ms, starting within 60 ms of the click, for Previous, Play/Pause and Next. The switch icon was captured on Server 2025 only, because it did not appear on Server 2022 in this setup.
- Clicking Play again partway through turned the morph back. Turning Windows' animation effects off while Taskplay was running stopped the animations at once, and the icons still changed.
- Under Wine, real pointer clicks, the Animate icons checkbox and "Hide song change buttons while paused" worked, including when an icon was removed while it was moving.
