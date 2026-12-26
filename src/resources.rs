// Resource IDs shared by `build.rs` (which writes the resource script) and the app.
//
// This file is pulled into `build.rs` with `include!`, so it must not contain
// inner attributes or inner doc comments.

/// The executable's own icon (Explorer, the settings window's title bar).
pub const APP_ICON: u16 = 1;

/// Every icon resource, with its file in `assets/icons`. The notification-area
/// icons are drawn by `animation.rs` instead, to fit any display scaling.
pub const ICON_FILES: &[(u16, &str)] = &[(APP_ICON, "Play.ico")];
