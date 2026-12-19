//! Platform-independent rules for what the notification area should show.

use std::time::{Duration, Instant};

use crate::resources::*;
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
    /// Left-to-right order in the notification area. The shell places a newly
    /// added icon after the ones already there, so icons are always added in
    /// this order (see [`plan_tray`]).
    pub const TRAY_ORDER: [Button; 4] = [Button::Previous, Button::PlayPause, Button::Next, Button::Switch];

    /// Position in [`Button::TRAY_ORDER`], used to index `[_; 4]` arrays.
    pub fn index(self) -> usize {
        match self {
            Button::Previous => 0,
            Button::PlayPause => 1,
            Button::Next => 2,
            Button::Switch => 3,
        }
    }

    /// The `uID` the icon is registered with.
    pub fn tray_id(self) -> u32 {
        self.index() as u32 + 1
    }

    pub fn from_tray_id(id: u32) -> Option<Button> {
        Button::TRAY_ORDER.into_iter().find(|b| b.tray_id() == id)
    }
}

/// Which buttons should be in the notification area, in [`Button::TRAY_ORDER`].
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

/// The icon resource and tooltip for a button. The play/pause button shows
/// what a click will do: pause while playing, play otherwise.
pub fn icon_for(button: Button, playing: bool, dark_icons: bool) -> (u16, &'static str) {
    let pick = |light: u16, dark: u16| if dark_icons { dark } else { light };
    match button {
        Button::Previous => (pick(ICON_PREVIOUS, ICON_PREVIOUS_DARK), "Previous"),
        Button::Switch => (pick(ICON_SWITCH, ICON_SWITCH_DARK), "Switch playback source"),
        Button::Next => (pick(ICON_NEXT, ICON_NEXT_DARK), "Next"),
        Button::PlayPause if playing => (pick(ICON_PAUSE, ICON_PAUSE_DARK), "Pause"),
        Button::PlayPause => (pick(ICON_PLAY, ICON_PLAY_DARK), "Play"),
    }
}

/// Icons to take out of and put into the notification area, in
/// [`Button::TRAY_ORDER`]. Removals go first, then additions in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayChanges<const N: usize> {
    pub remove: [bool; N],
    pub add: [bool; N],
}

/// Works out how to get from the icons that are `shown` to the ones that are
/// `wanted` while keeping them in [`Button::TRAY_ORDER`].
///
/// New icons can only go after the existing ones, so when an icon has to
/// appear to the left of one that is already shown, the icons from that point
/// on are taken out and added again.
pub fn plan_tray<const N: usize>(shown: [bool; N], wanted: [bool; N]) -> TrayChanges<N> {
    let staying = |i: usize| shown[i] && wanted[i];
    let first_reinsert = (0..N).find(|&i| wanted[i] && !shown[i] && (i + 1..N).any(staying));

    let mut changes = TrayChanges { remove: [false; N], add: [false; N] };
    for i in 0..N {
        let reinsert = first_reinsert.is_some_and(|first| i >= first);
        changes.remove[i] = shown[i] && (!wanted[i] || reinsert);
        changes.add[i] = wanted[i] && (!shown[i] || reinsert);
    }
    changes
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
        assert_eq!(icon_for(Button::PlayPause, false, false), (ICON_PLAY, "Play"));
        assert_eq!(icon_for(Button::PlayPause, true, false), (ICON_PAUSE, "Pause"));
        assert_eq!(icon_for(Button::PlayPause, true, true), (ICON_PAUSE_DARK, "Pause"));
        assert_eq!(icon_for(Button::Next, false, true), (ICON_NEXT_DARK, "Next"));
        assert_eq!(icon_for(Button::Previous, true, false), (ICON_PREVIOUS, "Previous"));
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
    fn tray_plan_preserves_order_for_all_four_button_transitions() {
        for from in 0..16 {
            for to in 0..16 {
                let mask = |n: usize| Button::TRAY_ORDER.map(|b| n & (1 << b.index()) != 0);
                let (shown, wanted) = (mask(from), mask(to));
                let plan = plan_tray(shown, wanted);
                let kept = (0..4).filter(|&i| shown[i] && !plan.remove[i]);
                let added = (0..4).filter(|&i| plan.add[i]);
                assert!(kept.chain(added).eq((0..4).filter(|&i| wanted[i])));
            }
        }
    }

    #[test]
    fn plan_from_nothing_adds_everything_wanted() {
        let plan = plan_tray([false; 3], [true, true, false]);
        assert_eq!(plan, TrayChanges { remove: [false; 3], add: [true, true, false] });
    }

    #[test]
    fn plan_with_no_change_does_nothing() {
        let plan = plan_tray([true, true, true], [true, true, true]);
        assert_eq!(plan, TrayChanges { remove: [false; 3], add: [false; 3] });
    }

    #[test]
    fn plan_removes_without_disturbing_the_rest() {
        let plan = plan_tray([true, true, true], [false, true, false]);
        assert_eq!(plan, TrayChanges { remove: [true, false, true], add: [false; 3] });
    }

    #[test]
    fn plan_appends_on_the_right_directly() {
        let plan = plan_tray([true, true, false], [true, true, true]);
        assert_eq!(plan, TrayChanges { remove: [false; 3], add: [false, false, true] });
    }

    #[test]
    fn plan_reinserts_to_put_an_icon_on_the_left() {
        // Hide-while-paused, then playback starts: previous must go left of play/pause.
        let plan = plan_tray([false, true, false], [true, true, true]);
        assert_eq!(plan, TrayChanges { remove: [false, true, false], add: [true, true, true] });

        // Only the icons from the insertion point on are re-added.
        let plan = plan_tray([true, false, true], [true, true, true]);
        assert_eq!(plan, TrayChanges { remove: [false, false, true], add: [false, true, true] });
    }

    #[test]
    fn plan_ignores_icons_that_are_leaving_anyway() {
        let plan = plan_tray([false, false, true], [true, false, false]);
        assert_eq!(plan, TrayChanges { remove: [false, false, true], add: [true, false, false] });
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
