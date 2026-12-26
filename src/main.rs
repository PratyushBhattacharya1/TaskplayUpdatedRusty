//! Taskplay: previous, play/pause and next buttons in the Windows notification
//! area.
//!
//! The platform-independent parts ([`settings`], [`model`], [`animation`]) build
//! and are tested on any OS; everything that talks to Windows is in [`win`].

#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod animation;
mod model;
#[allow(dead_code)]
mod resources;
mod settings;
#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    std::process::exit(win::run());

    #[cfg(not(windows))]
    {
        eprintln!("Taskplay runs on Windows only; build it for a Windows target.");
        std::process::exit(1);
    }
}
