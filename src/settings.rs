//! User settings and how they are stored.
//!
//! Settings live under `HKEY_CURRENT_USER\SOFTWARE\Taskplay`, with the same value
//! names and types as the C# version of Taskplay, so existing settings carry
//! over: switches are `REG_DWORD` 0/1 and the two millisecond values are
//! `REG_SZ`. The storage itself is behind the [`Store`] trait so this module can
//! be tested without a registry.

use std::io;
use std::ops::RangeInclusive;

/// Allowed values for [`Settings::sync_interval_ms`].
pub const SYNC_INTERVAL_MS: RangeInclusive<u32> = 100..=10_000;
/// Allowed values for [`Settings::pause_after_click_ms`].
pub const PAUSE_AFTER_CLICK_MS: RangeInclusive<u32> = 0..=10_000;

/// Registry value names.
pub mod names {
    pub const SWITCHING: &str = "SourceSwitching";
    pub const HIDE_SINGLE: &str = "HideSingleSource";
    pub const HANDOFF: &str = "PlaybackHandoff";
    pub const SHOW_METADATA: &str = "ShowSourceMetadata";
    pub const HIDE_UNSUPPORTED: &str = "HideUnsupportedControls";
    pub const DARK_ICONS: &str = "DarkMode";
    pub const ANIMATE_ICONS: &str = "AnimateIcons";
    pub const SHOW_NEXT: &str = "ShowNextButton";
    pub const SHOW_PREVIOUS: &str = "ShowPrevButton";
    pub const SYNC_ENABLED: &str = "SyncEnabled";
    pub const SYNC_INTERVAL: &str = "SyncInterval";
    pub const PAUSE_AFTER_CLICK: &str = "PauseSyncAfterClick";
    pub const HIDE_SKIP_WHILE_PAUSED: &str = "DontShowSkipWhilePaused";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub switching: bool,
    pub hide_single: bool,
    pub handoff: bool,
    pub show_metadata: bool,
    pub hide_unsupported: bool,
    /// Use the dark glyphs, which suit a light taskbar.
    pub dark_icons: bool,
    /// Play a short animation when an icon is clicked or play/pause changes.
    pub animate_icons: bool,
    pub show_next: bool,
    pub show_previous: bool,
    /// Follow what is actually playing (Windows media sessions) instead of
    /// only flipping the play/pause icon on click.
    pub sync_enabled: bool,
    /// How often to check the playback state.
    pub sync_interval_ms: u32,
    /// How long to ignore the playback state after the play/pause button is
    /// clicked, so the icon doesn't flicker while the player reacts.
    pub pause_after_click_ms: u32,
    /// Remove the next and previous buttons while nothing is playing.
    pub hide_skip_while_paused: bool,
}

impl Settings {
    /// The settings a new user gets. Dark icons are the default on a light
    /// taskbar.
    pub fn defaults(light_taskbar: bool) -> Self {
        Settings {
            dark_icons: light_taskbar,
            animate_icons: true,
            switching: true,
            hide_single: true,
            handoff: false,
            show_metadata: true,
            hide_unsupported: true,
            show_next: true,
            show_previous: true,
            sync_enabled: true,
            sync_interval_ms: 500,
            pause_after_click_ms: 3000,
            hide_skip_while_paused: false,
        }
    }

    /// Reads the settings. Like the C# version, any value that is missing is
    /// written back with its default; values that can't be read fall back to
    /// the default without being overwritten.
    pub fn load(store: &mut impl Store, light_taskbar: bool) -> Self {
        let d = Self::defaults(light_taskbar);
        Settings {
            dark_icons: load_bool(store, names::DARK_ICONS, d.dark_icons),
            animate_icons: load_bool(store, names::ANIMATE_ICONS, d.animate_icons),
            switching: load_bool(store, names::SWITCHING, d.switching),
            hide_single: load_bool(store, names::HIDE_SINGLE, d.hide_single),
            handoff: load_bool(store, names::HANDOFF, d.handoff),
            show_metadata: load_bool(store, names::SHOW_METADATA, d.show_metadata),
            hide_unsupported: load_bool(store, names::HIDE_UNSUPPORTED, d.hide_unsupported),
            show_next: load_bool(store, names::SHOW_NEXT, d.show_next),
            show_previous: load_bool(store, names::SHOW_PREVIOUS, d.show_previous),
            sync_enabled: load_bool(store, names::SYNC_ENABLED, d.sync_enabled),
            sync_interval_ms: load_ms(store, names::SYNC_INTERVAL, d.sync_interval_ms, &SYNC_INTERVAL_MS),
            pause_after_click_ms: load_ms(
                store,
                names::PAUSE_AFTER_CLICK,
                d.pause_after_click_ms,
                &PAUSE_AFTER_CLICK_MS,
            ),
            hide_skip_while_paused: load_bool(store, names::HIDE_SKIP_WHILE_PAUSED, d.hide_skip_while_paused),
        }
    }

    pub fn save(&self, store: &mut impl Store) -> io::Result<()> {
        let flag = |b: bool| RawValue::Dword(b.into());
        let ms = |n: u32| RawValue::Text(n.to_string());
        store.set(names::DARK_ICONS, flag(self.dark_icons))?;
        store.set(names::ANIMATE_ICONS, flag(self.animate_icons))?;
        store.set(names::SWITCHING, flag(self.switching))?;
        store.set(names::HIDE_SINGLE, flag(self.hide_single))?;
        store.set(names::HANDOFF, flag(self.handoff))?;
        store.set(names::SHOW_METADATA, flag(self.show_metadata))?;
        store.set(names::HIDE_UNSUPPORTED, flag(self.hide_unsupported))?;
        store.set(names::SHOW_NEXT, flag(self.show_next))?;
        store.set(names::SHOW_PREVIOUS, flag(self.show_previous))?;
        store.set(names::SYNC_ENABLED, flag(self.sync_enabled))?;
        store.set(names::SYNC_INTERVAL, ms(self.sync_interval_ms))?;
        store.set(names::PAUSE_AFTER_CLICK, ms(self.pause_after_click_ms))?;
        store.set(names::HIDE_SKIP_WHILE_PAUSED, flag(self.hide_skip_while_paused))?;
        Ok(())
    }
}

/// A stored value, as read from or written to the registry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawValue {
    Dword(u32),
    Text(String),
}

/// Somewhere settings can be kept.
pub trait Store {
    fn get(&self, name: &str) -> Option<RawValue>;
    fn set(&mut self, name: &str, value: RawValue) -> io::Result<()>;
}

fn load_bool(store: &mut impl Store, name: &str, default: bool) -> bool {
    match store.get(name) {
        Some(value) => parse_bool(&value).unwrap_or(default),
        None => {
            // Best effort: failing to record a default changes nothing for this run.
            let _ = store.set(name, RawValue::Dword(default.into()));
            default
        }
    }
}

fn load_ms(store: &mut impl Store, name: &str, default: u32, range: &RangeInclusive<u32>) -> u32 {
    let parsed = match store.get(name) {
        Some(RawValue::Dword(n)) => Some(n),
        Some(RawValue::Text(text)) => parse_number(&text),
        None => {
            let _ = store.set(name, RawValue::Text(default.to_string()));
            None
        }
    };
    parsed.map_or(default, |n| n.clamp(*range.start(), *range.end()))
}

fn parse_bool(value: &RawValue) -> Option<bool> {
    match value {
        RawValue::Dword(n) => Some(*n != 0),
        RawValue::Text(text) => match text.trim().to_ascii_lowercase().as_str() {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        },
    }
}

/// Parses a whole number of milliseconds, accepting the decimal form
/// (`"500.0"`) too. Negative or non-numeric text gives `None`.
fn parse_number(text: &str) -> Option<u32> {
    let text = text.trim();
    text.parse::<u32>().ok().or_else(|| {
        text.parse::<f64>()
            .ok()
            .filter(|f| f.is_finite() && *f >= 0.0)
            .map(|f| f.round().min(f64::from(u32::MAX)) as u32)
    })
}

/// Reads a milliseconds field from the settings window: out-of-range numbers
/// are clamped, and anything that isn't a number gives `fallback`.
pub fn parse_ms_field(text: &str, range: &RangeInclusive<u32>, fallback: u32) -> u32 {
    parse_number(text).map_or(fallback, |n| n.clamp(*range.start(), *range.end()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MemoryStore(HashMap<String, RawValue>);

    impl Store for MemoryStore {
        fn get(&self, name: &str) -> Option<RawValue> {
            self.0.get(name).cloned()
        }
        fn set(&mut self, name: &str, value: RawValue) -> io::Result<()> {
            self.0.insert(name.to_owned(), value);
            Ok(())
        }
    }

    #[test]
    fn missing_values_get_defaults_written_back_in_the_csharp_format() {
        let mut store = MemoryStore::default();
        let settings = Settings::load(&mut store, false);
        assert_eq!(settings, Settings::defaults(false));
        assert_eq!(store.get(names::DARK_ICONS), Some(RawValue::Dword(0)));
        assert_eq!(store.get(names::SHOW_NEXT), Some(RawValue::Dword(1)));
        assert_eq!(store.get(names::SYNC_INTERVAL), Some(RawValue::Text("500".into())));
        assert_eq!(store.get(names::PAUSE_AFTER_CLICK), Some(RawValue::Text("3000".into())));
        assert_eq!(store.0.len(), 13);
    }

    #[test]
    fn dark_icons_default_follows_the_taskbar() {
        assert!(Settings::defaults(true).dark_icons);
        assert!(!Settings::defaults(false).dark_icons);
    }

    #[test]
    fn save_then_load_round_trips() {
        let mut store = MemoryStore::default();
        let settings = Settings {
            dark_icons: true,
            animate_icons: false,
            show_next: false,
            show_previous: true,
            sync_enabled: false,
            sync_interval_ms: 250,
            switching: false,
            hide_single: false,
            handoff: true,
            show_metadata: false,
            hide_unsupported: false,
            pause_after_click_ms: 0,
            hide_skip_while_paused: true,
        };
        settings.save(&mut store).unwrap();
        assert_eq!(Settings::load(&mut store, false), settings);
    }

    #[test]
    fn csharp_settings_survive_loading_and_saving() {
        // Keep these independent of the Rust constants so renames fail the test.
        let mut store = MemoryStore(HashMap::from([
            ("DarkMode".into(), RawValue::Dword(1)),
            ("ShowNextButton".into(), RawValue::Dword(0)),
            ("ShowPrevButton".into(), RawValue::Dword(1)),
            ("SyncEnabled".into(), RawValue::Dword(0)),
            ("SyncInterval".into(), RawValue::Text("10000".into())),
            ("PauseSyncAfterClick".into(), RawValue::Text("0".into())),
            ("DontShowSkipWhilePaused".into(), RawValue::Dword(1)),
        ]));
        let mut expected = store.0.clone();
        expected.insert("AnimateIcons".into(), RawValue::Dword(1));
        expected.insert("SourceSwitching".into(), RawValue::Dword(1));
        expected.insert("HideSingleSource".into(), RawValue::Dword(1));
        expected.insert("PlaybackHandoff".into(), RawValue::Dword(0));
        expected.insert("ShowSourceMetadata".into(), RawValue::Dword(1));
        expected.insert("HideUnsupportedControls".into(), RawValue::Dword(1));
        let settings = Settings::load(&mut store, false);
        assert_eq!(
            settings,
            Settings {
                dark_icons: true,
                animate_icons: true,
                show_next: false,
                show_previous: true,
                sync_enabled: false,
                sync_interval_ms: 10000,
                switching: true,
                hide_single: true,
                handoff: false,
                show_metadata: true,
                hide_unsupported: true,
                pause_after_click_ms: 0,
                hide_skip_while_paused: true,
            }
        );
        assert_eq!(store.0, expected);
        store.0.clear();
        settings.save(&mut store).unwrap();
        assert_eq!(store.0, expected);
    }

    #[test]
    fn existing_values_are_read_not_overwritten() {
        let mut store = MemoryStore::default();
        store.set(names::SHOW_NEXT, RawValue::Dword(0)).unwrap();
        store.set(names::SYNC_INTERVAL, RawValue::Text("1000".into())).unwrap();
        let settings = Settings::load(&mut store, true);
        assert!(!settings.show_next);
        assert_eq!(settings.sync_interval_ms, 1000);
        assert_eq!(store.get(names::SYNC_INTERVAL), Some(RawValue::Text("1000".into())));
    }

    #[test]
    fn bad_or_out_of_range_values_are_tolerated() {
        let mut store = MemoryStore::default();
        store.set(names::SYNC_INTERVAL, RawValue::Text("5".into())).unwrap();
        store.set(names::PAUSE_AFTER_CLICK, RawValue::Text("soon".into())).unwrap();
        store.set(names::SYNC_ENABLED, RawValue::Text("maybe".into())).unwrap();
        store.set(names::SHOW_PREVIOUS, RawValue::Text("0".into())).unwrap();
        let settings = Settings::load(&mut store, false);
        assert_eq!(settings.sync_interval_ms, 100, "clamped to the minimum");
        assert_eq!(settings.pause_after_click_ms, 3000, "unreadable, so the default");
        assert!(settings.sync_enabled, "unreadable, so the default");
        assert!(!settings.show_previous);
        // An unreadable value is left alone rather than replaced.
        assert_eq!(store.get(names::PAUSE_AFTER_CLICK), Some(RawValue::Text("soon".into())));
    }

    #[test]
    fn numbers_may_be_dwords_or_decimals() {
        let mut store = MemoryStore::default();
        store.set(names::SYNC_INTERVAL, RawValue::Dword(750)).unwrap();
        store.set(names::PAUSE_AFTER_CLICK, RawValue::Text(" 1500.0 ".into())).unwrap();
        let settings = Settings::load(&mut store, false);
        assert_eq!(settings.sync_interval_ms, 750);
        assert_eq!(settings.pause_after_click_ms, 1500);
    }

    #[test]
    fn settings_window_fields_are_clamped_or_fall_back() {
        assert_eq!(parse_ms_field("250", &SYNC_INTERVAL_MS, 500), 250);
        assert_eq!(parse_ms_field("99999", &SYNC_INTERVAL_MS, 500), 10_000);
        assert_eq!(parse_ms_field("0", &SYNC_INTERVAL_MS, 500), 100);
        assert_eq!(parse_ms_field("0", &PAUSE_AFTER_CLICK_MS, 3000), 0);
        assert_eq!(parse_ms_field("", &PAUSE_AFTER_CLICK_MS, 3000), 3000);
        assert_eq!(parse_ms_field("-5", &PAUSE_AFTER_CLICK_MS, 3000), 3000);
    }
}
