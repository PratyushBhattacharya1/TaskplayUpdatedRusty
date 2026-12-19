# Taskplay for Windows

Control playback from the Windows notification area. Taskplay adds **Previous**, **Play/Pause** and **Next** icons to the system tray. It sends the same media keys as a keyboard and can follow playback changes made in other apps.

![Taskplay media controls in the Windows notification area](Taskplay.png)

## Get started

Taskplay runs on 64-bit Windows 10 version 1903 or later and Windows 11. The Rust version ships as a single executable and requires no .NET installation.

1. Get `Taskplay.exe` from [Releases](https://github.com/PratyushBhattacharya1/TaskplayUpdatedRusty/releases) when available, or download the Taskplay artifact from a [successful Windows build](https://github.com/PratyushBhattacharya1/TaskplayUpdatedRusty/actions/workflows/ci.yml).
2. Extract the executable if needed, put it in a permanent folder and run it.
3. Left-click an icon to control playback. Right-click any icon for **Settings** or **Exit**.

If the icons are hidden, open the tray overflow menu (**^**) and drag them onto the taskbar. On Windows 11, you can also use **Settings > Personalization > Taskbar > Other system tray icons**.

### Upgrading from C#

Exit the previous version before starting the Rust build. Taskplay reads your existing preferences from `HKEY_CURRENT_USER\SOFTWARE\Taskplay`. If you start Taskplay with Windows, open **Settings** in the new copy, confirm **Start Taskplay with Windows** is checked and click **OK** to update the startup path.

## Settings

Click **OK** to apply changes immediately. Playback sync uses Windows media sessions. If any session reports that it is playing, Taskplay shows the Pause icon. Players that do not report their state may still respond to media keys.

| Setting | Behavior |
| --- | --- |
| Start Taskplay with Windows | Runs the current executable when you sign in. |
| Dark taskbar icons | Uses dark icons for a light taskbar. The first run follows your taskbar theme. |
| Show next / previous song button | Controls each skip button independently. |
| Hide song change buttons while paused | Hides both skip buttons when Taskplay shows Play. |
| Enable playback state sync | Follows playback changes in other apps. When disabled, only a click on Play/Pause toggles the displayed state. |
| Playback check interval | Checks every 500 ms by default. Accepts 100–10,000 ms. |
| Time to pause sync after a click | Ignores playback updates briefly after a Play/Pause click to prevent flicker. Defaults to 3,000 ms and accepts 0–10,000 ms. |

## Windows x64 benchmarks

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

### Cross-compile from Debian or Ubuntu

```sh
rustup target add x86_64-pc-windows-gnu
sudo apt install gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64
cargo build --locked --release --target x86_64-pc-windows-gnu
```

The cross-compiled executable is written to `target/x86_64-pc-windows-gnu/release/Taskplay.exe`.

## License

[GNU General Public License v3.0](LICENSE)
