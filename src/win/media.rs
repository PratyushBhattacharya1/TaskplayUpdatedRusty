//! Media keys, and watching what is playing.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use windows::Media::Control::{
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

use crate::model::Button;

/// Presses and releases the media key for `button`, which Windows hands to
/// whichever player is in control of media playback.
pub fn press(button: Button) {
    let key = match button {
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

enum Command {
    Configure { enabled: bool, interval: Duration },
    Stop,
}

/// A background thread that checks the Windows media sessions every
/// `interval` and posts `message` to a window with `wParam` = 1 if anything is
/// playing, 0 if not.
///
/// It polls rather than subscribing to session events, as the C# version did,
/// because those events are not delivered reliably to every kind of process.
pub struct PlaybackWatcher {
    commands: Sender<Command>,
}

impl PlaybackWatcher {
    pub fn spawn(notify: HWND, message: u32, enabled: bool, interval: Duration) -> PlaybackWatcher {
        let (commands, receiver) = mpsc::channel();
        // HWND is not Send; the thread only uses it to post messages.
        let notify = notify.0 as isize;
        thread::Builder::new()
            .name("playback-watcher".into())
            .spawn(move || watch(HWND(notify as _), message, receiver, enabled, interval))
            .expect("failed to start the playback watcher thread");
        PlaybackWatcher { commands }
    }

    pub fn configure(&self, enabled: bool, interval: Duration) {
        let _ = self.commands.send(Command::Configure { enabled, interval });
    }

    pub fn stop(&self) {
        let _ = self.commands.send(Command::Stop);
    }
}

fn watch(notify: HWND, message: u32, commands: Receiver<Command>, mut enabled: bool, mut interval: Duration) {
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let mut sessions = Sessions::default();

    loop {
        if enabled
            && let Some(playing) = sessions.anything_playing()
            && unsafe { PostMessageW(Some(notify), message, WPARAM(playing.into()), LPARAM(0)) }.is_err()
        {
            break; // The window is gone.
        }

        let command = if enabled {
            match commands.recv_timeout(interval) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            }
        };
        match command {
            Some(Command::Configure { enabled: e, interval: i }) => (enabled, interval) = (e, i),
            Some(Command::Stop) => break,
            None => {}
        }
    }

    drop(sessions);
    unsafe { RoUninitialize() };
}

/// The media session manager, requested lazily and requested again if it
/// stops working (for example when Explorer restarts).
#[derive(Default)]
struct Sessions {
    manager: Option<SessionManager>,
    next_attempt: Option<Instant>,
}

impl Sessions {
    const RETRY_DELAY: Duration = Duration::from_secs(10);

    /// `None` when the media sessions can't be read (e.g. on Windows versions
    /// without them).
    fn anything_playing(&mut self) -> Option<bool> {
        let manager = self.manager()?;
        match any_session_playing(&manager) {
            Ok(playing) => Some(playing),
            Err(_) => {
                self.manager = None;
                None
            }
        }
    }

    fn manager(&mut self) -> Option<SessionManager> {
        if self.manager.is_none() {
            let now = Instant::now();
            if self.next_attempt.is_some_and(|at| now < at) {
                return None;
            }
            self.manager = SessionManager::RequestAsync().and_then(|request| request.join()).ok();
            self.next_attempt = self.manager.is_none().then(|| now + Self::RETRY_DELAY);
        }
        self.manager.clone()
    }
}

fn any_session_playing(manager: &SessionManager) -> windows::core::Result<bool> {
    let sessions = manager.GetSessions()?;
    // A session can disappear while it is being read; skip it rather than fail.
    Ok((&sessions).into_iter().any(|session| {
        session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .is_ok_and(|status| status == PlaybackStatus::Playing)
    }))
}
