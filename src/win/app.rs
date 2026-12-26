//! The hidden window that owns the notification-area icons, and the message
//! loop.
//!
//! State lives in an `Rc<App>` with `Cell` fields rather than behind a
//! `RefCell` borrow, because Win32 calls such as `TrackPopupMenuEx` and
//! `Shell_NotifyIconW` can call back into the window procedure before they
//! return.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WAIT_ABANDONED, WAIT_OBJECT_0,
    WPARAM,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::Controls::{
    ICC_STANDARD_CLASSES, ICC_UPDOWN_CLASS, INITCOMMONCONTROLSEX, InitCommonControlsEx, LoadIconWithScaleDown,
};
use windows::Win32::UI::Shell::{NIN_SELECT, NINF_KEY};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics, HICON, KillTimer,
    MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG, MSGFLT_ALLOW,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SM_CXSMICON,
    SM_MENUDROPALIGNMENT, SetForegroundWindow, SetTimer, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenuEx, TranslateMessage, WM_APP, WM_CONTEXTMENU, WM_DESTROY,
    WM_ENDSESSION, WM_LBUTTONUP, WM_NULL, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_TIMER, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use super::media::{PlaybackWatcher, Snapshot};
use super::registry::{self, SettingsStore};
use super::settings_window;
use super::theme;
use super::tray::{self, DrawnIcon, WM_TRAY_CALLBACK};
use super::util::{hiword, int_resource, loword, signed_x, signed_y, wide};
use crate::animation::{self, Animation};
use crate::model::{self, Button, SyncGate};
use crate::resources::{APP_ICON, ICON_FILES};
use crate::settings::Settings;

const WINDOW_CLASS: PCWSTR = w!("TaskplayTrayWindow");
const SINGLE_INSTANCE_MUTEX: PCWSTR = w!(r"Local\TaskplayUpdated.SingleInstance");

/// Posted when the playback watcher publishes a new snapshot.
const WM_PLAYBACK_STATE: u32 = WM_APP + 2;
/// Posted by the settings window after it saved new settings.
pub const WM_SETTINGS_SAVED: u32 = WM_APP + 3;

/// Retries adding icons the shell refused (it may not be ready yet at sign-in).
const RETRY_TIMER: usize = 1;
const RETRY_DELAY_MS: u32 = 2000;
/// Shows the next frame. Only runs while an icon is moving.
const ANIMATION_TIMER: usize = 2;

/// Sent when an icon is selected with the keyboard (Space or Enter).
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;

const MENU_SETTINGS: u32 = 1;
const MENU_EXIT: u32 = 2;
const MENU_AUTO: u32 = 3;
const MENU_SOURCE: u32 = 4;

/// Pressing Enter on a focused icon can report the key selection twice.
const KEY_SELECT_REPEAT: Duration = Duration::from_millis(250);

struct App {
    hwnd: HWND,
    /// Broadcast when Explorer (and with it the notification area) restarts.
    taskbar_created: u32,
    icons: Vec<(u16, HICON)>,
    /// Width and height of the icons, in pixels.
    icon_size: i32,
    watcher: PlaybackWatcher,
    settings: Cell<Settings>,
    playing: Cell<bool>,
    /// Which icons are in the notification area, in `Button::TRAY_ORDER`.
    shown: Cell<[bool; 4]>,
    /// The icon resource and tooltip each shown icon has, or is moving to.
    showing: RefCell<[Option<(u16, String)>; 4]>,
    animations: Cell<[Option<Animation>; 4]>,
    /// The last frame given to the shell for each icon that is moving.
    frames: RefCell<[Option<DrawnIcon>; 4]>,
    snapshot: RefCell<Snapshot>,
    gate: Cell<SyncGate>,
    /// Set while the icons are being changed; see `window_proc`.
    syncing: Cell<bool>,
    last_key_select: Cell<Option<Instant>>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

fn current() -> Option<Rc<App>> {
    APP.with(|app| app.borrow().clone())
}

pub fn run() -> i32 {
    unsafe {
        // ShellExecute (the GitHub link) expects a single-threaded apartment.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }

    if !acquire_single_instance() {
        message_box("Taskplay is already running.", false);
        return 0;
    }

    unsafe {
        let classes = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_UPDOWN_CLASS,
        };
        let _ = InitCommonControlsEx(&classes);
    }
    theme::update_menus();

    let Ok(instance) = (unsafe { GetModuleHandleW(None) }).map(HINSTANCE::from) else {
        return 1;
    };
    let hwnd = match create_window(instance) {
        Ok(hwnd) => hwnd,
        Err(error) => {
            message_box(&format!("Taskplay couldn't start.\n\n{error}"), true);
            return 1;
        }
    };

    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    unsafe {
        // Lets the message through if Taskplay runs elevated.
        let _ = ChangeWindowMessageFilterEx(hwnd, taskbar_created, MSGFLT_ALLOW, None);
    }

    let settings = load_settings();
    let watcher = PlaybackWatcher::spawn(hwnd, WM_PLAYBACK_STATE, settings);
    let icon_size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    let app = Rc::new(App {
        hwnd,
        taskbar_created,
        icons: load_icons(instance, icon_size),
        icon_size,
        watcher,
        settings: Cell::new(settings),
        playing: Cell::new(false),
        shown: Cell::new([false; 4]),
        showing: RefCell::default(),
        animations: Cell::default(),
        frames: RefCell::default(),
        snapshot: RefCell::default(),
        gate: Cell::default(),
        syncing: Cell::new(false),
        last_key_select: Cell::new(None),
    });
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
    app.sync_tray();
    drop(app);

    let mut message = MSG::default();
    loop {
        // 0 means WM_QUIT, -1 an error.
        if unsafe { GetMessageW(&mut message, None, 0, 0) }.0 <= 0 {
            break;
        }
        if settings_window::handle_dialog_message(&message) {
            continue;
        }
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    message.wParam.0 as i32
}

/// Returns false if another copy of Taskplay is running in this session.
fn acquire_single_instance() -> bool {
    unsafe {
        // The handle is deliberately kept open for the life of the process.
        let Ok(mutex) = CreateMutexW(None, true, SINGLE_INSTANCE_MUTEX) else {
            return true;
        };
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        // The other copy may be on its way out; give it a moment.
        let wait = WaitForSingleObject(mutex, 1500);
        wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED
    }
}

fn create_window(instance: HINSTANCE) -> windows::core::Result<HWND> {
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        // A hidden top-level window rather than a message-only one, so it
        // receives broadcasts such as TaskbarCreated and WM_SETTINGCHANGE.
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            WINDOW_CLASS,
            w!("Taskplay"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

fn load_settings() -> Settings {
    Settings::load(&mut SettingsStore, registry::system_uses_light_theme())
}

fn load_icons(instance: HINSTANCE, size: i32) -> Vec<(u16, HICON)> {
    ICON_FILES
        .iter()
        .filter(|(id, _)| *id != APP_ICON)
        .filter_map(|&(id, _)| {
            let icon = unsafe { LoadIconWithScaleDown(Some(instance), int_resource(id), size, size) };
            icon.ok().map(|icon| (id, icon))
        })
        .collect()
}

fn message_box(text: &str, error: bool) {
    let text = wide(text);
    let style = if error { MB_OK | MB_ICONERROR } else { MB_OK | MB_ICONINFORMATION };
    unsafe {
        MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Taskplay"), style);
    }
}

extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(app) = current() else {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };

    // Shell_NotifyIconW can let messages sent by other processes through while
    // it waits for Explorer. Anything that changes the icons waits its turn.
    let changes_icons = message == app.taskbar_created
        || matches!(message, WM_TRAY_CALLBACK | WM_PLAYBACK_STATE | WM_SETTINGS_SAVED | WM_TIMER);
    if changes_icons && app.syncing.get() {
        if message == WM_TIMER && wparam.0 == ANIMATION_TIMER {
            return LRESULT(0); // The next tick catches up.
        }
        unsafe {
            let _ = PostMessageW(Some(hwnd), message, wparam, lparam);
        }
        return LRESULT(0);
    }

    match message {
        _ if message == app.taskbar_created => app.on_taskbar_created(),
        WM_TRAY_CALLBACK => {
            let event = lparam.0 as usize;
            app.on_tray_event(loword(event), hiword(event), wparam.0);
        }
        WM_PLAYBACK_STATE => app.on_playback_state(),
        WM_SETTINGS_SAVED => app.reload_settings(),
        WM_TIMER if wparam.0 == RETRY_TIMER => {
            unsafe {
                let _ = KillTimer(Some(hwnd), RETRY_TIMER);
            }
            app.sync_tray();
        }
        WM_TIMER if wparam.0 == ANIMATION_TIMER => app.show_frames(),
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            theme::update_menus();
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
        WM_ENDSESSION if wparam.0 != 0 => app.remove_icons(),
        WM_DESTROY => {
            app.shut_down();
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn source_tip(button: Button, action: &str, state: &Snapshot, settings: Settings) -> String {
    if !settings.switching || !settings.show_metadata || !matches!(button, Button::Switch | Button::PlayPause)
    {
        return action.into();
    }
    let target = state.selected.or(state.current);
    let Some(index) = state.sources.iter().position(|s| Some(s.id) == target) else {
        return action.into();
    };
    let source = &state.sources[index];
    let status = if source.playing { "Playing" } else { "Paused" };
    let mode = if state.selected.is_none() { "Automatic · " } else { "" };
    format!(
        "{action}\n{mode}{status} · {} of {}\n{}",
        index + 1,
        state.sources.len(),
        source.label(settings.show_metadata)
    )
}

impl App {
    fn on_tray_event(&self, event: u32, id: u32, anchor: usize) {
        let Some(button) = Button::from_tray_id(id) else { return };
        match event {
            WM_LBUTTONUP => self.click(button),
            NIN_KEYSELECT => {
                let now = Instant::now();
                let repeat = self
                    .last_key_select
                    .replace(Some(now))
                    .is_some_and(|last| now.duration_since(last) < KEY_SELECT_REPEAT);
                if !repeat {
                    self.click(button);
                }
            }
            WM_CONTEXTMENU => self.show_menu(signed_x(anchor), signed_y(anchor)),
            _ => {}
        }
    }

    fn click(&self, button: Button) {
        if button == Button::Switch {
            if self.settings.get().switching {
                self.watcher.cycle();
                self.animate(button);
                self.show_frames();
            }
            return;
        }
        let selected = self.snapshot.borrow().selected;
        self.watcher.control(button, selected);
        if button == Button::PlayPause {
            // Show the new state straight away, and don't let the next few
            // playback checks undo it before the player has reacted.
            let pause = Duration::from_millis(self.settings.get().pause_after_click_ms.into());
            let mut gate = self.gate.get();
            gate.close_for(Instant::now(), pause);
            self.gate.set(gate);
            self.set_playing(!self.playing.get());
            self.sync_tray();
        } else {
            self.animate(button);
            self.show_frames();
        }
    }

    fn on_playback_state(&self) {
        let snapshot = self.watcher.latest();
        let settings = self.settings.get();
        if !settings.switching && snapshot.selected.is_some() {
            return; // The worker hasn't processed the new settings yet.
        }
        let changed_source = snapshot.selected != self.snapshot.borrow().selected;
        let mut gate = if changed_source { SyncGate::default() } else { self.gate.get() };
        let update = changed_source || gate.accepts_update(settings.sync_enabled, Instant::now());
        self.gate.set(gate);
        let changed_state = update && self.set_playing(snapshot.playing);
        if changed_state || *self.snapshot.borrow() != snapshot {
            self.snapshot.replace(snapshot);
            self.sync_tray();
        }
    }

    /// Returns whether this changes the play/pause icon, which the caller then
    /// has to sync.
    fn set_playing(&self, playing: bool) -> bool {
        let changed = self.playing.replace(playing) != playing;
        if changed {
            self.animate(Button::PlayPause);
        }
        changed
    }

    /// Sets an icon in motion. The caller shows the first frame.
    fn animate(&self, button: Button) {
        let i = button.index();
        if !self.settings.get().animate_icons || !self.shown.get()[i] || !theme::animations_enabled() {
            return;
        }
        let mut animations = self.animations.get();
        animations[i] = Some(Animation::start(button, animations[i], Instant::now()));
        self.animations.set(animations);
        unsafe {
            SetTimer(Some(self.hwnd), ANIMATION_TIMER, animation::FRAME_MS, None);
        }
    }

    /// Moves every animation on, and stops the timer after the last one.
    fn show_frames(&self) {
        let mut moving = false;
        let mut complete = true;
        self.syncing.set(true);
        for button in Button::TRAY_ORDER {
            let i = button.index();
            if self.animations.get()[i].is_none() {
                continue;
            }
            let (icon, frame) = self.image(button);
            if !self.shown.get()[i] {
                self.stop_animation(button);
            } else if tray::set_image(self.hwnd, button.tray_id(), icon) {
                if frame.is_none() {
                    self.stop_animation(button);
                }
                moving |= frame.is_some();
                self.keep_frame(button, frame);
            } else {
                // The retry puts the icon in its resting state.
                self.stop_animation(button);
                self.showing.borrow_mut()[i] = None;
                complete = false;
            }
        }
        self.syncing.set(false);
        unsafe {
            if !moving {
                let _ = KillTimer(Some(self.hwnd), ANIMATION_TIMER);
            }
            if !complete {
                SetTimer(Some(self.hwnd), RETRY_TIMER, RETRY_DELAY_MS, None);
            }
        }
    }

    fn stop_animation(&self, button: Button) {
        let mut animations = self.animations.get();
        animations[button.index()] = None;
        self.animations.set(animations);
        self.keep_frame(button, None);
    }

    /// Replaces the frame kept for an icon once the shell has a newer image.
    fn keep_frame(&self, button: Button, frame: Option<DrawnIcon>) {
        self.frames.borrow_mut()[button.index()] = frame;
    }

    /// What a button looks like at this moment: its icon, or a frame, which has
    /// to be kept for as long as the shell may use it.
    fn image(&self, button: Button) -> (HICON, Option<DrawnIcon>) {
        let (playing, dark) = (self.playing.get(), self.settings.get().dark_icons);
        let frame = self.animations.get()[button.index()]
            .and_then(|animation| animation.progress(Instant::now()))
            .and_then(|t| {
                DrawnIcon::new(&animation::frame(button, playing, t, self.icon_size as usize, dark))
            });
        match frame {
            Some(frame) => (frame.handle(), Some(frame)),
            None => (self.icon(model::icon_for(button, playing, dark).0), None),
        }
    }

    fn reload_settings(&self) {
        let settings = load_settings();
        let previous = self.settings.replace(settings);
        if previous.sync_enabled != settings.sync_enabled {
            self.gate.set(SyncGate::default());
        }
        self.watcher.configure(settings);
        self.sync_tray();
    }

    fn on_taskbar_created(&self) {
        // Explorer restarted, and our icons went with it.
        self.shown.set([false; 4]);
        self.showing.take();
        theme::update_menus();
        self.sync_tray();
    }

    /// Brings the notification area in line with the settings and the
    /// playback state.
    fn sync_tray(&self) {
        self.syncing.set(true);
        let complete = self.apply_tray();
        self.syncing.set(false);
        if !complete {
            unsafe {
                SetTimer(Some(self.hwnd), RETRY_TIMER, RETRY_DELAY_MS, None);
            }
        }
    }

    /// Returns false if the shell refused a change.
    fn apply_tray(&self) -> bool {
        let settings = self.settings.get();
        let playing = self.playing.get();
        let mut shown = self.shown.get();
        let mut showing = self.showing.take();
        let snapshot = self.snapshot.borrow().clone();
        let skips =
            snapshot.sources.iter().find(|s| Some(s.id) == snapshot.selected).map(|s| (s.previous, s.next));
        let wanted = model::tray_visibility(&settings, playing, snapshot.sources.len(), skips);
        let changes = model::plan_tray(shown, wanted);

        for button in Button::TRAY_ORDER {
            let i = button.index();
            if changes.remove[i] {
                tray::remove(self.hwnd, button.tray_id());
                shown[i] = false;
                showing[i] = None;
            }
        }

        let mut complete = true;
        for button in Button::TRAY_ORDER {
            let i = button.index();
            let (resource, tip) = model::icon_for(button, playing, settings.dark_icons);
            if !wanted[i] {
                continue;
            }
            let tip = source_tip(button, tip, &snapshot, settings);
            if changes.add[i] {
                let (icon, frame) = self.image(button);
                if !tray::add(self.hwnd, button.tray_id(), icon, &tip) {
                    // Add the rest on the retry so they stay in order.
                    complete = false;
                    break;
                }
                self.keep_frame(button, frame);
                shown[i] = true;
                showing[i] = Some((resource, tip));
            } else if showing[i].as_ref().is_none_or(|(id, text)| *id != resource || *text != tip) {
                let (icon, frame) = self.image(button);
                if tray::modify(self.hwnd, button.tray_id(), icon, &tip) {
                    self.keep_frame(button, frame);
                    showing[i] = Some((resource, tip));
                } else {
                    complete = false;
                }
            }
        }

        self.shown.set(shown);
        self.showing.replace(showing);
        complete
    }

    fn icon(&self, resource: u16) -> HICON {
        self.icons.iter().find(|(id, _)| *id == resource).map(|&(_, icon)| icon).unwrap_or_default()
    }

    fn remove_icons(&self) {
        let shown = self.shown.replace([false; 4]);
        self.showing.take();
        for button in Button::TRAY_ORDER {
            if shown[button.index()] {
                tray::remove(self.hwnd, button.tray_id());
            }
        }
    }

    fn show_menu(&self, x: i32, y: i32) {
        let hwnd = self.hwnd;
        // Keep the exact IDs that built the menu even if sessions change
        // while TrackPopupMenuEx runs its own message loop.
        let snapshot = self.snapshot.borrow().clone();
        let command = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            if self.settings.get().switching && !snapshot.sources.is_empty() {
                let append = |id: u32, text: &str, checked: bool| {
                    let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
                    let _ = AppendMenuW(menu, flags, id as usize, PCWSTR(wide(text).as_ptr()));
                };
                append(MENU_AUTO, "Automatic (Windows default)", snapshot.selected.is_none());
                for (i, source) in snapshot.sources.iter().enumerate() {
                    let status = if source.playing { "Playing" } else { "Paused" };
                    let label = source.label(self.settings.get().show_metadata).replace('&', "&&");
                    let text = format!("{}. {label}\t{status}", i + 1);
                    append(MENU_SOURCE + i as u32, &text, snapshot.selected == Some(source.id));
                }
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS as usize, w!("&Settings"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT as usize, w!("E&xit"));

            // Without this the menu doesn't close when the user clicks elsewhere.
            let _ = SetForegroundWindow(hwnd);
            let align =
                if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | align;
            let command = TrackPopupMenuEx(menu, flags.0, x, y, hwnd, None);
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            command.0 as u32
        };

        match command {
            MENU_AUTO => self.watcher.select(None),
            id if id >= MENU_SOURCE => {
                if let Some(source) = snapshot.sources.get((id - MENU_SOURCE) as usize) {
                    self.watcher.select(Some(source.id));
                }
            }
            MENU_SETTINGS => settings_window::open(hwnd),
            MENU_EXIT => unsafe {
                let _ = DestroyWindow(hwnd);
            },
            _ => {}
        }
    }

    fn shut_down(&self) {
        settings_window::close();
        self.remove_icons();
        self.watcher.stop();
        let app = APP.with(|slot| slot.borrow_mut().take());
        drop(app);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        for &(_, icon) in &self.icons {
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
    }
}
