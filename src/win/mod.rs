//! Everything that talks to Windows.

mod app;
mod media;
mod registry;
mod settings_window;
mod theme;
mod tray;
mod util;

/// Runs Taskplay until the user exits; returns the process exit code.
pub fn run() -> i32 {
    app::run()
}
