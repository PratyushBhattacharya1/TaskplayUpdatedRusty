// Resource IDs shared by `build.rs` (which writes the resource script) and the app.
//
// This file is pulled into `build.rs` with `include!`, so it must not contain
// inner attributes or inner doc comments.

/// The executable's own icon (Explorer, the settings window's title bar).
pub const APP_ICON: u16 = 1;

/// White glyphs, for a dark taskbar.
pub const ICON_PLAY: u16 = 101;
pub const ICON_PAUSE: u16 = 102;
pub const ICON_NEXT: u16 = 103;
pub const ICON_PREVIOUS: u16 = 104;
pub const ICON_SWITCH: u16 = 105;

/// Dark glyphs, for a light taskbar ("Dark taskbar icons" in the settings).
pub const ICON_PLAY_DARK: u16 = 111;
pub const ICON_PAUSE_DARK: u16 = 112;
pub const ICON_NEXT_DARK: u16 = 113;
pub const ICON_PREVIOUS_DARK: u16 = 114;
pub const ICON_SWITCH_DARK: u16 = 115;

/// Every icon resource, with its file in `assets/icons`.
pub const ICON_FILES: &[(u16, &str)] = &[
    (ICON_SWITCH, "Switch.ico"),
    (ICON_SWITCH_DARK, "SwitchDark.ico"),
    (APP_ICON, "Play.ico"),
    (ICON_PLAY, "Play.ico"),
    (ICON_PAUSE, "Pause.ico"),
    (ICON_NEXT, "Forward.ico"),
    (ICON_PREVIOUS, "Backward.ico"),
    (ICON_PLAY_DARK, "PlayDark.ico"),
    (ICON_PAUSE_DARK, "PauseDark.ico"),
    (ICON_NEXT_DARK, "ForwardDark.ico"),
    (ICON_PREVIOUS_DARK, "BackwardDark.ico"),
];
