//! Media keys, and watching what is playing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::Foundation::{IAsyncOperation, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    SendInput, VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, RuntimeType};

use crate::{model::Button, settings::Settings};

/// How long to wait for an answer. A player that hangs never gives one.
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// How long to wait for both players to report a handoff.
const HANDOFF_TIMEOUT: Duration = Duration::from_millis(500);
/// How long a player can take to change tracks before it counts as paused.
const CHANGING_TIMEOUT: Duration = Duration::from_secs(5);

/// Presses and releases the media key for `button`, which Windows hands to
/// whichever player is in control of media playback.
fn press(button: Button) {
    let key = match button {
        Button::Switch => return,
        Button::Previous => VK_MEDIA_PREV_TRACK,
        Button::PlayPause => VK_MEDIA_PLAY_PAUSE,
        Button::Next => VK_MEDIA_NEXT_TRACK,
    };
    let inputs =
        [key_input(key, KEYEVENTF_EXTENDEDKEY), key_input(key, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)];
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

fn key_input(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: u64,
    pub app: String,
    pub title: String,
    pub playing: bool,
    pub previous: bool,
    pub next: bool,
}

impl Source {
    pub fn label(&self, show_metadata: bool) -> String {
        if show_metadata && !self.title.is_empty() {
            format!("{} — {}", self.app, self.title)
        } else {
            self.app.clone()
        }
    }
}

/// Only plain data crosses the thread boundary. Session objects remain on the worker.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub sources: Vec<Source>,
    pub selected: Option<u64>,
    pub current: Option<u64>,
    pub playing: bool,
}

enum Command {
    Configure(Settings),
    Select(Option<u64>),
    Cycle,
    Control(Button, Option<u64>),
    Stop,
}

#[derive(Default, Clone)]
struct Shared(Arc<Mutex<Snapshot>>);

pub struct PlaybackWatcher {
    commands: Sender<Command>,
    shared: Shared,
}

impl PlaybackWatcher {
    pub fn spawn(notify: HWND, message: u32, settings: Settings) -> Self {
        let (commands, receiver) = mpsc::channel();
        let shared = Shared::default();
        let worker = shared.clone();
        let notify = notify.0 as isize;
        thread::Builder::new()
            .name("playback-watcher".into())
            .spawn(move || watch(HWND(notify as _), message, receiver, settings, worker))
            .expect("failed to start the playback watcher thread");
        Self { commands, shared }
    }

    pub fn latest(&self) -> Snapshot {
        self.shared.0.lock().unwrap().clone()
    }

    pub fn configure(&self, settings: Settings) {
        let _ = self.commands.send(Command::Configure(settings));
    }

    pub fn select(&self, id: Option<u64>) {
        let _ = self.commands.send(Command::Select(id));
    }

    pub fn cycle(&self) {
        let _ = self.commands.send(Command::Cycle);
    }

    pub fn control(&self, button: Button, target: Option<u64>) {
        let _ = self.commands.send(Command::Control(button, target));
    }

    pub fn stop(&self) {
        let _ = self.commands.send(Command::Stop);
    }
}

fn watch(notify: HWND, message: u32, commands: Receiver<Command>, mut settings: Settings, shared: Shared) {
    let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let mut sessions = Sessions::default();
    let mut clicked = false;
    loop {
        let polling = settings.sync_enabled || settings.switching;
        // After a click, wait for the next timed check. The player needs a moment
        // to react, and its old status would undo the optimistic click.
        if !clicked {
            if polling && initialized {
                sessions.refresh(settings);
            } else {
                sessions.clear();
            }
            // A repeated status can correct an optimistic click once the sync gate expires.
            let snapshot = sessions.snapshot();
            let playing = snapshot.playing;
            *shared.0.lock().unwrap() = snapshot;
            if unsafe { PostMessageW(Some(notify), message, WPARAM(playing.into()), LPARAM(0)) }.is_err() {
                break;
            }
        }
        clicked = false;
        let command = if polling {
            match commands.recv_timeout(Duration::from_millis(settings.sync_interval_ms.into())) {
                Ok(command) => command,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Ok(command) = commands.recv() else { break };
            command
        };
        match command {
            Command::Configure(new) => settings = new,
            Command::Stop => break,
            Command::Cycle if settings.switching => {
                let id = next_id(&sessions.entries, sessions.selected.or(sessions.current));
                sessions.select(id, settings.handoff);
            }
            Command::Select(id) if settings.switching => sessions.select(id, settings.handoff),
            Command::Control(button, target) => {
                sessions.control(button, target);
                clicked = true;
            }
            _ => {}
        }
    }
    drop(sessions);
    if initialized {
        unsafe { RoUninitialize() };
    }
}

struct Entry {
    session: Session,
    app_id: HSTRING,
    source: Source,
    changing_since: Option<Instant>,
    refresh_label: Option<Instant>,
    pending_title: Option<Receiver<String>>,
    title_changed: Arc<AtomicBool>,
    subscription: Option<i64>,
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.unsubscribe();
    }
}

impl Entry {
    fn unsubscribe(&mut self) {
        if let Some(token) = self.subscription.take() {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
    }

    /// Carries on with the object that Windows replaced the old one with.
    fn reconnect(&mut self, session: Session) {
        self.unsubscribe();
        self.session = session;
        self.refresh_label = None;
        self.pending_title = None;
    }
}

fn app_id(session: &Session) -> HSTRING {
    session.SourceAppUserModelId().unwrap_or_default()
}

/// The position of `id`, if exactly one of `ids` is equal to it.
fn only<'a>(ids: impl IntoIterator<Item = &'a HSTRING>, id: &HSTRING) -> Option<usize> {
    let mut found = ids.into_iter().enumerate().filter(|(_, other)| *other == id);
    let (index, _) = found.next()?;
    found.next().is_none().then_some(index)
}

/// Waits for the result, unless that fails or takes too long.
fn wait<T: RuntimeType + Send>(operation: IAsyncOperation<T>) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    let started = operation.when(move |result| {
        let _ = tx.send(result);
    });
    started.ok().and_then(|()| rx.recv_timeout(REPLY_TIMEOUT).ok()?.ok())
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(100)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn app_name(raw: &str) -> String {
    let name = raw.rsplit(['\\', '/']).next().unwrap_or(raw);
    let name = name
        .split_once('!')
        .map_or(name, |(package, _)| package.rsplit_once('_').map_or(package, |(prefix, _)| prefix));
    let name = clean(name.strip_suffix(".exe").unwrap_or(name));
    if name.is_empty() { "Media player".into() } else { name }
}

impl Entry {
    fn new(session: Session, id: u64) -> Self {
        let app_id = app_id(&session);
        let app = app_name(&app_id.to_string_lossy());
        Self {
            session,
            app_id,
            source: Source { id, app, title: String::new(), playing: false, previous: false, next: false },
            changing_since: None,
            refresh_label: None,
            pending_title: None,
            title_changed: Arc::default(),
            subscription: None,
        }
    }

    fn update(&mut self, settings: Settings, selected: bool) {
        if let Ok(info) = self.session.GetPlaybackInfo() {
            if let Ok(status) = info.PlaybackStatus() {
                if status == PlaybackStatus::Changing {
                    // Some players report this between two tracks. Keep the last state.
                    let since = self.changing_since.get_or_insert_with(Instant::now);
                    self.source.playing &= since.elapsed() < CHANGING_TIMEOUT;
                } else {
                    self.changing_since = None;
                    self.source.playing = status == PlaybackStatus::Playing;
                }
            }
            if selected
                && settings.hide_unsupported
                && let Ok(c) = info.Controls()
            {
                self.source.previous = c.IsPreviousEnabled().unwrap_or(false);
                self.source.next = c.IsNextEnabled().unwrap_or(false);
            }
        }
        if !settings.switching || !settings.show_metadata {
            self.unsubscribe();
            self.source.title.clear();
            self.refresh_label = None;
            self.pending_title = None;
            return;
        }
        // A slow player must not stall control requests while we wait for its title.
        // Dropping an entry also discards any late reply from the old session.
        if let Some(rx) = &self.pending_title {
            let title = match rx.try_recv() {
                Ok(value) => value,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => String::new(),
            };
            self.pending_title = None;
            self.source.title = title;
        }
        if self.title_changed.swap(false, Ordering::Relaxed)
            || self.refresh_label.is_none_or(|t| Instant::now() >= t)
        {
            // Read titles on change. Poll infrequently as a fallback for
            // players that miss notifications, and detach when the session ends.
            if self.subscription.is_none() {
                let dirty = self.title_changed.clone();
                self.subscription = self
                    .session
                    .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        dirty.store(true, Ordering::Relaxed);
                        Ok(())
                    }))
                    .ok();
            }
            let (tx, rx) = mpsc::channel();
            self.pending_title = Some(rx);
            if let Ok(request) = self.session.TryGetMediaPropertiesAsync() {
                let _ = request.when(move |result| {
                    if let Ok(title) = result.and_then(|p| p.Title()) {
                        let _ = tx.send(clean(&title.to_string_lossy()));
                    }
                });
            }
            let interval = if self.subscription.is_some() { 60 } else { 5 };
            self.refresh_label = Some(Instant::now() + Duration::from_secs(interval));
        }
    }

    fn playing(&self) -> Option<bool> {
        self.session
            .GetPlaybackInfo()
            .and_then(|i| i.PlaybackStatus())
            .ok()
            .map(|s| s == PlaybackStatus::Playing || (s == PlaybackStatus::Changing && self.source.playing))
    }

    fn request(&self, action: Action) -> bool {
        match action {
            Action::Pause => self.session.TryPauseAsync(),
            Action::Play => self.session.TryPlayAsync(),
        }
        .ok()
        .and_then(wait)
        .unwrap_or(false)
    }
}

#[derive(Default)]
struct Sessions {
    manager: Option<SessionManager>,
    next_attempt: Option<Instant>,
    next_id: u64,
    entries: Vec<Entry>,
    selected: Option<u64>,
    current: Option<u64>,
    /// Started by a handoff. Shown as playing once, even if it's a bit slow to say so.
    started: Option<u64>,
}

impl Sessions {
    fn clear(&mut self) {
        self.manager = None;
        self.entries.clear();
        self.selected = None;
        self.current = None;
    }

    fn refresh(&mut self, settings: Settings) {
        if self.manager.is_none() {
            if self.next_attempt.is_some_and(|t| Instant::now() < t) {
                return;
            }
            self.manager = SessionManager::RequestAsync().ok().and_then(wait);
            self.next_attempt = self.manager.is_none().then(|| Instant::now() + Duration::from_secs(10));
        }
        let Some(manager) = &self.manager else { return };
        let Ok(list) = manager.GetSessions() else {
            self.clear();
            return;
        };
        let current = manager.GetCurrentSession().ok();
        let app_ids: Vec<_> = (&list).into_iter().map(|session| app_id(&session)).collect();
        let started = self.started.take();
        let mut old = std::mem::take(&mut self.entries);
        for (session, id) in (&list).into_iter().zip(&app_ids) {
            // COM identity distinguishes sessions even when two tabs share an app ID.
            let mut entry = if let Some(i) = old.iter().position(|e| e.session == session) {
                old.swap_remove(i)
            } else if let Some(i) = only(&app_ids, id).and(only(old.iter().map(|e| &e.app_id), id)) {
                // Windows replaces every object when any session opens or closes.
                let mut entry = old.swap_remove(i);
                entry.reconnect(session);
                entry
            } else {
                self.next_id += 1;
                Entry::new(session, self.next_id)
            };
            entry.update(settings, self.selected == Some(entry.source.id));
            entry.source.playing |= started == Some(entry.source.id);
            self.entries.push(entry);
        }
        // Playing a session can reorder the OS list. Keep cycling order stable.
        self.entries.sort_unstable_by_key(|e| e.source.id);
        // The current session is always a separate object, so go by app ID. If
        // several sessions share it, one that is playing is the best guess.
        self.current = current.and_then(|current| {
            let id = app_id(&current);
            let sources = self.entries.iter().filter(|e| e.app_id == id).map(|e| &e.source);
            sources.min_by_key(|source| !source.playing).map(|source| source.id)
        });
        if !settings.switching || self.find(self.selected).is_none() {
            self.selected = None;
        }
    }

    fn find(&self, id: Option<u64>) -> Option<&Entry> {
        self.entries.iter().find(|e| Some(e.source.id) == id)
    }

    fn snapshot(&self) -> Snapshot {
        let playing = match self.find(self.selected) {
            Some(e) => e.source.playing,
            None => self.entries.iter().any(|e| e.source.playing),
        };
        Snapshot {
            sources: self.entries.iter().map(|e| e.source.clone()).collect(),
            selected: self.selected,
            current: self.current,
            playing,
        }
    }

    fn select(&mut self, id: Option<u64>, handoff: bool) {
        if id.is_none() {
            self.selected = None;
            return;
        }
        let Some(new) = self.find(id) else { return };
        let previous = self.selected.or(self.current);
        if handoff
            && previous != id
            && let Some(old) = self.find(previous)
            && old.playing() == Some(true)
            && let Some(playing) = new.playing()
            && transfer(playing, |action| old.request(action), || new.request(Action::Play))
        {
            // Until both players report the change, the next switch would
            // misjudge which of them to pause.
            let start = Instant::now();
            while (old.playing() == Some(true) || new.playing() == Some(false))
                && start.elapsed() < HANDOFF_TIMEOUT
            {
                thread::sleep(Duration::from_millis(10));
            }
            self.started = id;
        }
        self.selected = id;
    }

    fn control(&self, button: Button, target: Option<u64>) {
        // Never send global keys for a stale menu or rejected targeted request.
        if target != self.selected {
            return;
        }
        if self.selected.is_none() {
            press(button);
            return;
        }
        let Some(e) = self.find(self.selected) else { return };
        let request = match button {
            Button::Previous => e.session.TrySkipPreviousAsync(),
            Button::Next => e.session.TrySkipNextAsync(),
            Button::PlayPause => {
                if let Ok(c) = e.session.GetPlaybackInfo().and_then(|i| i.Controls())
                    && !c.IsPlayPauseToggleEnabled().unwrap_or(false)
                {
                    match e.playing() {
                        Some(true) => e.session.TryPauseAsync(),
                        Some(false) => e.session.TryPlayAsync(),
                        None => return,
                    }
                } else {
                    e.session.TryTogglePlayPauseAsync()
                }
            }
            Button::Switch => return,
        };
        // Don't wait: a player that hangs would block every other command.
        let _ = request.and_then(|op| op.when(|_| ()));
    }
}

fn next_id(entries: &[Entry], from: Option<u64>) -> Option<u64> {
    let ids: Vec<_> = entries.iter().map(|e| e.source.id).collect();
    cycle(&ids, from)
}

fn cycle(ids: &[u64], from: Option<u64>) -> Option<u64> {
    let index = ids.iter().position(|id| Some(*id) == from).map_or(0, |i| (i + 1) % ids.len());
    ids.get(index).copied()
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Pause,
    Play,
}

/// Returns whether the new source has taken over.
fn transfer(already_playing: bool, old: impl Fn(Action) -> bool, start: impl FnOnce() -> bool) -> bool {
    if !old(Action::Pause) {
        return false;
    }
    let playing = already_playing || start();
    if !playing {
        old(Action::Play);
    }
    playing
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn cycles_stable_ids() {
        assert_eq!(cycle(&[], None), None);
        assert_eq!(cycle(&[1, 4, 7], None), Some(1));
        assert_eq!(cycle(&[1, 4, 7], Some(4)), Some(7));
        assert_eq!(cycle(&[1, 4, 7], Some(7)), Some(1));
    }
    #[test]
    fn failed_transfer_recovers_old_source() {
        let actions = RefCell::new(Vec::new());
        assert!(!transfer(
            false,
            |a| {
                actions.borrow_mut().push(a);
                true
            },
            || false,
        ));
        assert_eq!(*actions.borrow(), [Action::Pause, Action::Play]);
    }
    #[test]
    fn pause_failure_or_active_destination_never_starts_a_second_player() {
        assert!(!transfer(false, |_| false, || panic!()));
        assert!(transfer(true, |_| true, || panic!()));
    }
    #[test]
    fn replaced_sessions_match_only_by_a_unique_app_id() {
        let ids = ["a", "b", "a"].map(HSTRING::from);
        assert_eq!(only(&ids, &"b".into()), Some(1));
        assert_eq!(only(&ids, &"a".into()), None);
        assert_eq!(only(&ids, &"c".into()), None);
    }
    #[test]
    fn hidden_metadata_omits_even_cached_titles() {
        let source = Source {
            id: 1,
            app: "Player".into(),
            title: "Track".into(),
            playing: true,
            previous: false,
            next: false,
        };
        assert_eq!(source.label(true), "Player — Track");
        assert_eq!(source.label(false), "Player");
    }

    #[test]
    fn sanitize_labels() {
        assert_eq!(app_name(r"C:\apps\MyPlayer.exe"), "MyPlayer");
        assert_eq!(clean("title\n\t\u{202e}"), "title");
    }
}

#[cfg(test)]
mod live;
