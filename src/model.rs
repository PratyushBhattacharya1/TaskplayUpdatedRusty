//! Platform-independent rules for what the notification area should show.

use std::time::{Duration, Instant};

use crate::settings::Settings;

/// One of Taskplay's notification-area icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
    Switch,
}

impl Button {
    /// The order to add the icons in. The shell puts an icon it hasn't seen
    /// before to the left of the others, so this is right to left. After that it
    /// remembers the icon's place, even if the icon is added again. `Switch` is
    /// last because it often appears later than the rest.
    pub const TRAY_ORDER: [Button; 4] = [Button::Next, Button::PlayPause, Button::Previous, Button::Switch];

    /// Position in `[_; 4]` arrays.
    pub fn index(self) -> usize {
        match self {
            Button::Previous => 0,
            Button::PlayPause => 1,
            Button::Next => 2,
            Button::Switch => 3,
        }
    }

    /// The `uID` the icon is registered with. The shell remembers icons by it, so
    /// a different ID would lose the place people have dragged an icon to.
    pub fn tray_id(self) -> u32 {
        self.index() as u32 + 1
    }

    pub fn from_tray_id(id: u32) -> Option<Button> {
        Button::TRAY_ORDER.into_iter().find(|b| b.tray_id() == id)
    }
}

/// Whether previous, play/pause and next should be in the notification area.
pub fn visible_buttons(settings: &Settings, playing: bool) -> [bool; 3] {
    let skip_buttons = playing || !settings.hide_skip_while_paused;
    [settings.show_previous && skip_buttons, true, settings.show_next && skip_buttons]
}

/// In Automatic mode keyboard media keys can still work when session
/// capabilities are unavailable. Only filter skips for an explicit target.
pub fn tray_visibility(
    settings: &Settings,
    playing: bool,
    count: usize,
    selected_skips: Option<(bool, bool)>,
) -> [bool; 4] {
    let [mut previous, play, mut next] = visible_buttons(settings, playing);
    if settings.switching
        && settings.hide_unsupported
        && let Some((back, forward)) = selected_skips
    {
        previous &= back;
        next &= forward;
    }
    let switch = settings.switching && count > 0 && (!settings.hide_single || count > 1);
    [previous, play, next, switch]
}

/// The tooltip for a button. The play/pause button shows what a click will do:
/// pause while playing, play otherwise.
pub fn tip_for(button: Button, playing: bool) -> &'static str {
    match button {
        Button::Previous => "Previous",
        Button::Switch => "Switch playback source",
        Button::Next => "Next",
        Button::PlayPause if playing => "Pause",
        Button::PlayPause => "Play",
    }
}

/// After the play/pause button is clicked, the playback state reported by
/// Windows is ignored for a while so the optimistic icon change isn't undone
/// before the player has reacted.
#[derive(Clone, Copy, Debug, Default)]
pub struct SyncGate {
    closed_until: Option<Instant>,
}

impl SyncGate {
    /// An in-flight poll can finish after the user disables sync.
    pub fn accepts_update(&mut self, enabled: bool, now: Instant) -> bool {
        enabled && self.is_open(now)
    }

    pub fn close_for(&mut self, now: Instant, duration: Duration) {
        self.closed_until = now.checked_add(duration);
    }

    fn is_open(&mut self, now: Instant) -> bool {
        match self.closed_until {
            Some(until) if now < until => false,
            _ => {
                self.closed_until = None;
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(show_previous: bool, show_next: bool, hide_skip_while_paused: bool) -> Settings {
        Settings { show_previous, show_next, hide_skip_while_paused, ..Settings::defaults(false) }
    }

    #[test]
    fn tray_ids_stay_the_same_between_versions() {
        let buttons = [Button::Previous, Button::PlayPause, Button::Next, Button::Switch];
        assert_eq!(buttons.map(Button::tray_id), [1, 2, 3, 4]);
    }

    #[test]
    fn tray_ids_round_trip() {
        for button in Button::TRAY_ORDER {
            assert_eq!(Button::from_tray_id(button.tray_id()), Some(button));
        }
        assert_eq!(Button::from_tray_id(0), None);
        assert_eq!(Button::from_tray_id(5), None);
    }

    #[test]
    fn play_pause_is_always_visible() {
        for playing in [false, true] {
            assert_eq!(visible_buttons(&settings(false, false, true), playing), [false, true, false]);
        }
    }

    #[test]
    fn skip_buttons_follow_their_settings() {
        assert_eq!(visible_buttons(&settings(true, true, false), false), [true, true, true]);
        assert_eq!(visible_buttons(&settings(true, false, false), true), [true, true, false]);
        assert_eq!(visible_buttons(&settings(false, true, false), true), [false, true, true]);
    }

    #[test]
    fn skip_buttons_can_hide_while_paused() {
        let s = settings(true, true, true);
        assert_eq!(visible_buttons(&s, false), [false, true, false]);
        assert_eq!(visible_buttons(&s, true), [true, true, true]);
    }

    #[test]
    fn icons_show_the_next_action_and_follow_the_theme() {
        assert_eq!(tip_for(Button::PlayPause, false), "Play");
        assert_eq!(tip_for(Button::PlayPause, true), "Pause");
        assert_eq!(tip_for(Button::Next, false), "Next");
        assert_eq!(tip_for(Button::Previous, true), "Previous");
    }

    #[test]
    fn source_icon_and_capabilities_follow_settings() {
        let mut s = Settings::defaults(false);
        let skips = Some((false, true));
        assert_eq!(tray_visibility(&s, true, 2, skips), [false, true, true, true]);
        assert_eq!(tray_visibility(&s, true, 1, None), [true, true, true, false]);
        s.hide_single = false;
        assert!(!tray_visibility(&s, true, 0, None)[3]);
        assert!(tray_visibility(&s, true, 1, None)[3]);
        s.hide_unsupported = false;
        assert_eq!(tray_visibility(&s, true, 2, skips), [true; 4]);
        s.hide_skip_while_paused = true;
        assert_eq!(tray_visibility(&s, false, 2, skips), [false, true, false, true]);
        s.switching = false;
        assert_eq!(tray_visibility(&s, true, 2, skips), [true, true, true, false]);
    }

    #[test]
    fn disabled_sync_rejects_late_polls_even_after_the_pause() {
        let mut gate = SyncGate::default();
        let now = Instant::now();
        gate.close_for(now, Duration::from_secs(1));
        assert!(!gate.accepts_update(false, now + Duration::from_secs(2)));
        assert!(gate.accepts_update(true, now + Duration::from_secs(2)));
    }

    #[test]
    fn sync_gate_closes_for_the_given_time() {
        let start = Instant::now();
        let mut gate = SyncGate::default();
        assert!(gate.is_open(start));
        gate.close_for(start, Duration::from_millis(3000));
        assert!(!gate.is_open(start + Duration::from_millis(2999)));
        assert!(gate.is_open(start + Duration::from_millis(3000)));
        assert!(gate.is_open(start + Duration::from_millis(1)), "stays open once reopened");
    }

    #[test]
    fn sync_gate_with_zero_pause_stays_open() {
        let start = Instant::now();
        let mut gate = SyncGate::default();
        gate.close_for(start, Duration::ZERO);
        assert!(gate.is_open(start));
    }
}
