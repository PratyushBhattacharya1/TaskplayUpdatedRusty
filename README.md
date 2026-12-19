# TaskplayUpdated (Rust)

![Screenshot](Taskplay.png)

Taskplay is a small utility that adds media playback controls (previous, play/pause and next) to the Windows notification area, also known as the system tray. This fork adds:

- the play/pause icon follows what is actually playing, so it updates when you play or pause from somewhere else
- each skip button can be hidden, and the skip buttons can hide themselves while nothing is playing
- light and dark icon sets for dark and light taskbars

This version is a rewrite of the C# / Windows Forms app in Rust. It is a single, roughly 500 KB `Taskplay.exe` with no .NET runtime to install, and it keeps its settings in the same place as before (`HKEY_CURRENT_USER\SOFTWARE\Taskplay`), so existing settings carry over.

Changes from the C# version:

- Settings take effect as soon as you press OK, without restarting the app.
- The settings window and the right-click menu follow Windows' light or dark mode, and the window scales with each monitor's DPI.
- The icons come back by themselves if Explorer restarts, and Taskplay keeps retrying if the taskbar isn't ready when it starts at sign-in.
- The buttons always appear in the order previous, play/pause, next.

## Requirements

64-bit Windows 10 version 1903 or later, or Windows 11. Following the playback state uses the Windows media session API, which players such as Spotify, browsers and the Media Player app report to.

## Using it

- **Left-click** an icon to skip back, play/pause or skip forward. Taskplay sends the same media keys a keyboard would.
- **Right-click** any of the icons for **Settings** and **Exit**.

Windows 11 puts new icons in the hidden-icons menu (^) at first. Drag them onto the taskbar, or turn them on under **Settings > Personalization > Taskbar > Other system tray icons**.

### Settings

| Setting | What it does |
| --- | --- |
| Start Taskplay with Windows | Adds Taskplay to your sign-in programs. |
| Dark taskbar icons | Dark glyphs for a light taskbar. On first run this matches your taskbar's theme. |
| Show next / previous song button | Shows or hides each skip button. |
| Hide song change buttons while paused | Shows the skip buttons only while something is playing. |
| Enable playback state sync | Keeps the play/pause icon in step with what is playing. When off, the icon only flips when you click it. |
| Playback check interval (ms) | How often the playback state is checked (100 to 10000). |
| Time to pause sync after a click (ms) | After you click play/pause, how long to wait before trusting the playback state again, so the icon doesn't flicker while the player responds (0 to 10000). |

## Download

Download `Taskplay.exe` from this repository's Releases page. Builds are also attached to every CI run on the Actions tab.

## Building

Install [Rust](https://rustup.rs). On Windows, the default MSVC toolchain also needs the Visual Studio Build Tools with the Windows SDK, which the Rust installer offers to set up. Then build:

```bash
cargo build --release
```

The app is written to `target\release\Taskplay.exe`.

To cross-compile from Linux, add the Windows target and MinGW, then build for that target:

```bash
rustup target add x86_64-pc-windows-gnu
```

```bash
sudo apt install gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64
```

```bash
cargo build --release --target x86_64-pc-windows-gnu
```

`cargo test` runs on any OS. It covers the settings handling and the tray icon logic.

### Layout

| Path | Contents |
| --- | --- |
| `src/settings.rs` | Settings, defaults, validation and how they are stored |
| `src/model.rs` | Which icons to show, in what order, and when to trust the playback state |
| `src/win/app.rs` | Hidden window, notification-area icons, right-click menu, message loop |
| `src/win/settings_window.rs` | The settings window |
| `src/win/media.rs` | Media keys and the playback-state watcher thread |
| `src/win/registry.rs`, `theme.rs`, `tray.rs` | Registry access, light/dark mode, `Shell_NotifyIcon` wrappers |
| `build.rs`, `assets/` | Embeds the icons, the application manifest and version information |

Pushing a tag such as `v4.0.0` builds `Taskplay.exe` on GitHub Actions and publishes it as a release.

## License

GPL-3.0. See [LICENSE](LICENSE).
