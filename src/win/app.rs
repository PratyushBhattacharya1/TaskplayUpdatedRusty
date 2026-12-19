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
    MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MF_SEPARATOR, MF_STRING, MSG, MSGFLT_ALLOW, MessageBoxW,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
    SM_MENUDROPALIGNMENT, SetForegroundWindow, SetTimer, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenuEx, TranslateMessage, WM_APP, WM_CONTEXTMENU, WM_DESTROY,
    WM_ENDSESSION, WM_LBUTTONUP, WM_NULL, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_TIMER, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use super::media::{self, PlaybackWatcher};
use super::registry::{self, SettingsStore};
use super::settings_window;
use super::theme;
use super::tray::{self, WM_TRAY_CALLBACK};
use super::util::{hiword, int_resource, loword, signed_x, signed_y, wide};
use crate::model::{self, Button, SyncGate};
use crate::resources::{APP_ICON, ICON_FILES};
use crate::settings::Settings;

const WINDOW_CLASS: PCWSTR = w!("TaskplayTrayWindow");
const SINGLE_INSTANCE_MUTEX: PCWSTR = w!(r"Local\TaskplayUpdated.SingleInstance");

/// Posted by the playback watcher; `wParam` is 1 while something is playing.
const WM_PLAYBACK_STATE: u32 = WM_APP + 2;
/// Posted by the settings window after it saved new settings.
pub const WM_SETTINGS_SAVED: u32 = WM_APP + 3;

/// Retries adding icons the shell refused (it may not be ready yet at sign-in).
const RETRY_TIMER: usize = 1;
const RETRY_DELAY_MS: u32 = 2000;

/// Sent when an icon is selected with the keyboard (Space or Enter).
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;

const MENU_SETTINGS: u32 = 1;
const MENU_EXIT: u32 = 2;

/// Pressing Enter on a focused icon can report the key selection twice.
const KEY_SELECT_REPEAT: Duration = Duration::from_millis(250);

struct App {
    hwnd: HWND,
    /// Broadcast when Explorer (and with it the notification area) restarts.
    taskbar_created: u32,
    icons: Vec<(u16, HICON)>,
    watcher: PlaybackWatcher,
    settings: Cell<Settings>,
    playing: Cell<bool>,
    /// Which icons are in the notification area, in `Button::TRAY_ORDER`.
    shown: Cell<[bool; 3]>,
    /// The icon resource each shown icon currently displays.
    showing: Cell<[Option<u16>; 3]>,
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
    let watcher = PlaybackWatcher::spawn(
        hwnd,
        WM_PLAYBACK_STATE,
        settings.sync_enabled,
        Duration::from_millis(settings.sync_interval_ms.into()),
    );
    let app = Rc::new(App {
        hwnd,
        taskbar_created,
        icons: load_icons(instance),
        watcher,
        settings: Cell::new(settings),
        playing: Cell::new(false),
        shown: Cell::new([false; 3]),
        showing: Cell::new([None; 3]),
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

fn load_icons(instance: HINSTANCE) -> Vec<(u16, HICON)> {
    let (width, height) = unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)) };
    ICON_FILES
        .iter()
        .filter(|(id, _)| *id != APP_ICON)
        .filter_map(|&(id, _)| {
            let icon = unsafe { LoadIconWithScaleDown(Some(instance), int_resource(id), width, height) };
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
        WM_PLAYBACK_STATE => app.on_playback_state(wparam.0 != 0),
        WM_SETTINGS_SAVED => app.reload_settings(),
        WM_TIMER if wparam.0 == RETRY_TIMER => {
            unsafe {
                let _ = KillTimer(Some(hwnd), RETRY_TIMER);
            }
            app.sync_tray();
        }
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
        media::press(button);
        if button == Button::PlayPause {
            // Show the new state straight away, and don't let the next few
            // playback checks undo it before the player has reacted.
            let pause = Duration::from_millis(self.settings.get().pause_after_click_ms.into());
            let mut gate = self.gate.get();
            gate.close_for(Instant::now(), pause);
            self.gate.set(gate);
            self.set_playing(!self.playing.get());
        }
    }

    fn on_playback_state(&self, playing: bool) {
        let mut gate = self.gate.get();
        let open = gate.accepts_update(self.settings.get().sync_enabled, Instant::now());
        self.gate.set(gate);
        if open {
            self.set_playing(playing);
        }
    }

    fn set_playing(&self, playing: bool) {
        if self.playing.replace(playing) != playing {
            self.sync_tray();
        }
    }

    fn reload_settings(&self) {
        let settings = load_settings();
        let previous = self.settings.replace(settings);
        if previous.sync_enabled != settings.sync_enabled {
            self.gate.set(SyncGate::default());
        }
        self.watcher
            .configure(settings.sync_enabled, Duration::from_millis(settings.sync_interval_ms.into()));
        self.sync_tray();
    }

    fn on_taskbar_created(&self) {
        // Explorer restarted, and our icons went with it.
        self.shown.set([false; 3]);
        self.showing.set([None; 3]);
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
        let mut showing = self.showing.get();
        let changes = model::plan_tray(shown, model::visible_buttons(&settings, playing));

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
            let icon = self.icon(resource);
            if changes.add[i] {
                if !tray::add(self.hwnd, button.tray_id(), icon, tip) {
                    // Add the rest on the retry so they stay in order.
                    complete = false;
                    break;
                }
                shown[i] = true;
                showing[i] = Some(resource);
            } else if shown[i] && showing[i] != Some(resource) {
                if tray::modify(self.hwnd, button.tray_id(), icon, tip) {
                    showing[i] = Some(resource);
                } else {
                    complete = false;
                }
            }
        }

        self.shown.set(shown);
        self.showing.set(showing);
        complete
    }

    fn icon(&self, resource: u16) -> HICON {
        self.icons.iter().find(|(id, _)| *id == resource).map(|&(_, icon)| icon).unwrap_or_default()
    }

    fn remove_icons(&self) {
        let shown = self.shown.replace([false; 3]);
        self.showing.set([None; 3]);
        for button in Button::TRAY_ORDER {
            if shown[button.index()] {
                tray::remove(self.hwnd, button.tray_id());
            }
        }
    }

    fn show_menu(&self, x: i32, y: i32) {
        let hwnd = self.hwnd;
        let command = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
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
