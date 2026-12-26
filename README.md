# Taskplay for Windows

Control playback from the Windows notification area. Taskplay adds **Previous**, **Play/Pause** and **Next** icons to the system tray. When multiple players are available, **Switch playback source** lets you choose which one to control.

![Taskplay media controls in the Windows notification area](Taskplay.png)

## Get started

Taskplay runs on 64-bit Windows 10 version 1903 or later and Windows 11. The Rust version ships as a single executable and requires no .NET installation.

1. Get `Taskplay.exe` from [Releases](https://github.com/PratyushBhattacharya1/TaskplayUpdatedRusty/releases) when available, or download the Taskplay artifact from a [successful Windows build](https://github.com/PratyushBhattacharya1/TaskplayUpdatedRusty/actions/workflows/ci.yml).
2. Extract the executable if needed, put it in a permanent folder and run it.
3. Left-click an icon to control playback. Right-click any icon for **Settings** or **Exit**.

If the icons are hidden, open the tray overflow menu (**^**) and drag them onto the taskbar. On Windows 11, you can also use **Settings > Personalization > Taskbar > Other system tray icons**.

### Upgrading from C#

Exit the previous version before starting the Rust build. Taskplay reads your existing preferences from `HKEY_CURRENT_USER\SOFTWARE\Taskplay`. If you start Taskplay with Windows, open **Settings** in the new copy, confirm **Start Taskplay with Windows** is checked and click **OK** to update the startup path.

## Switch playback sources

Open two players that report media sessions to Windows. Paused sessions count too.

- **Left-click the two arrows** to cycle through sources. Hover over the arrows or Play/Pause to see the source, playback state and track title when available.
- **Right-click any icon** to choose a specific source. The check mark shows your selection. Taskplay tracks that source until it disappears, you change it or you restart Taskplay.
- Choose **Automatic (Windows default)** to return to keyboard-style media keys. Automatic shows Pause if any session is playing. Selecting a player changes only Taskplay's controls. Your keyboard and other apps still follow Windows.

**Automatic handoff is off by default.** For example, switching from a playing podcast to a paused video leaves the podcast playing and the video paused. You can then control the video independently.

To transfer playback, enable **Pause current source and play the new one** in Settings. When the old source is playing, Taskplay requests a pause before starting the selected source. If the player rejects the pause, Taskplay skips the start. If the new player rejects the start, Taskplay tries to resume the previous one. Switching away from a paused source leaves playback alone.

Windows determines which sessions are available. Some browsers combine tabs or omit inactive players. When a selected player rejects a command, Taskplay won't redirect that command to another player.

## Settings

Click **OK** to apply changes immediately. Players that do not report a session may still respond to media keys in Automatic mode.

| Setting | Behavior |
| --- | --- |
| Start Taskplay with Windows | Runs the current executable when you sign in. |
| Dark taskbar icons | Uses dark icons for a light taskbar. The first run follows your taskbar theme. |
| Animate icons | Plays a short animation when you click an icon or playback starts or stops. Enabled by default. Icons stay still when Windows' **Animation effects** setting is off. |
| Show next / previous song button | Controls each skip button independently. |
| Hide song change buttons while paused | Hides both skip buttons when Taskplay shows Play. |
| Enable playback state sync | Follows external playback changes. When disabled, Play/Pause clicks and changes of source still update the icon. |
| Playback check interval | Checks every 500 ms by default. Accepts 100–10,000 ms. |
| Time to pause sync after a click | Ignores playback updates briefly after a Play/Pause click to prevent flicker. Defaults to 3,000 ms and accepts 0–10,000 ms. |
| Enable playback source switching | Enables the switch icon and menu choices. Enabled by default. |
| Hide switch button for a single source | Shows the switch icon only when two or more sessions are available. Enabled by default. |
| Pause current source and play the new one | Attempts playback handoff when switching from a playing source. Disabled by default. |
| Show app and track title on hover | Shows source details in tooltips. Turn off to hide these details in tooltips and omit track titles from the menu. |
| Hide unsupported skip buttons | Hides unavailable skip actions for an explicitly selected source. Enabled by default. |

## Windows x64 benchmarks

### Playback source switching in 4.1

With two muted test players and two additional Windows sessions, median launch time rose from 202 to 205 ms. The working set rose from 18.00 to 19.38 MiB. See the [Rust 4.0 and 4.1 comparison](benchmarks/windows-x64/playback-sources/README.md) for the raw data and test limits.

### Icon animations

Animations add no measurable cost while idle. An animated click uses 12 to 20 ms of processor time in total, up from 1 to 4 ms, mostly in Explorer. See the [measurements and limits](benchmarks/windows-x64/icon-animation/README.md).

### Rust 4.0 compared with C#

On one Windows machine, the Rust release reached three registered tray icons about five times faster and used about 26 MiB less resident memory during active playback. Its single executable was about 35 KiB larger than the C# executable, DLL and configuration file combined.

| Measurement | C# | Rust | Change |
| --- | ---: | ---: | ---: |
| Median launch to three tray icons | 1,087 ms | 218 ms | −79.9% |
| Active working set | 44.00 MiB | 17.73 MiB | −59.7% |
| Active private memory | 26.91 MiB | 2.43 MiB | −91.0% |
| Total files shipped, excluding shared runtimes | 332.68 KiB | 367.50 KiB | +10.5% |

The startup comparison used eight launches per build. A separate six-minute test alternated the playback state 240 times. Both builds showed the expected tray icons at all 360 observations per build. Rust private memory grew by 0.13 MiB and C# by 6.05 MiB. This short run cannot rule out longer-term leaks.

See the [test setup and limitations](benchmarks/windows-x64/README.md), [full comparison](benchmarks/windows-x64/comparison.csv) and [endurance results](benchmarks/windows-x64/endurance-summary.csv).

## Build and test

Install [Rust](https://rustup.rs) 1.88 or later. For the default Windows MSVC toolchain, install Visual Studio Build Tools with the C++ workload and Windows SDK.

```sh
cargo test --locked
cargo build --locked --release
```

The Windows executable is written to `target\release\Taskplay.exe`. Platform-independent tests cover settings and tray behavior. Windows also runs the shell registration test.

The [optional Windows integration test](tests/fixtures/README.md) runs two muted players and exercises targeted controls, handoff, track changes and recovery after a session closes.

### Cross-compile from Debian or Ubuntu

```sh
rustup target add x86_64-pc-windows-gnu
sudo apt install gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64
cargo build --locked --release --target x86_64-pc-windows-gnu
```

The cross-compiled executable is written to `target/x86_64-pc-windows-gnu/release/Taskplay.exe`.

## License

[GNU General Public License v3.0](LICENSE)
