//! Notification-area ("system tray") icons.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromWindow};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, FindWindowW, HICON, LR_DEFAULTCOLOR, SM_CXSMICON, WM_APP,
};
use windows::core::w;

use super::util::copy_wide;

/// The message the shell sends for mouse and keyboard events on an icon. With
/// `NOTIFYICON_VERSION_4`, `lParam` holds the event in its low word and the
/// icon's ID in its high word, and `wParam` holds the anchor point.
pub const WM_TRAY_CALLBACK: u32 = WM_APP + 1;

/// The width and height, in pixels, of an icon in the notification area at the
/// moment. Follows the display scaling of the monitor the taskbar is on, which
/// `GetSystemMetrics` only looks up once per process.
pub fn icon_size() -> usize {
    unsafe {
        let taskbar = FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default();
        let monitor = MonitorFromWindow(taskbar, MONITOR_DEFAULTTOPRIMARY);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(1) as usize
    }
}

fn data(hwnd: HWND, id: u32, icon: HICON, tip: &str) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: id,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: icon,
        ..Default::default()
    };
    copy_wide(&mut data.szTip, tip);
    data
}

/// Adds an icon; returns whether it is now in the notification area.
pub fn add(hwnd: HWND, id: u32, icon: HICON, tip: &str) -> bool {
    register(data(hwnd, id, icon, tip), |op, data| unsafe { Shell_NotifyIconW(op, data).as_bool() })
}

fn register(
    mut data: NOTIFYICONDATAW,
    mut notify: impl FnMut(windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE, &NOTIFYICONDATAW) -> bool,
) -> bool {
    let added = notify(NIM_ADD, &data);
    // When the shell is busy (for example right after sign-in) NIM_ADD can
    // report failure even though the icon was added, so check by updating it.
    if !added && !notify(NIM_MODIFY, &data) {
        return false;
    }
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // The window procedure only understands version 4 callbacks. Roll back
    // an unusable icon so the normal retry timer can register it again.
    if !notify(NIM_SETVERSION, &data) {
        notify(NIM_DELETE, &data);
        return false;
    }
    true
}

#[test]
fn registration_requires_version_four_even_after_recovering_a_duplicate() {
    for added in [false, true] {
        let mut calls = vec![];
        assert!(!register(NOTIFYICONDATAW::default(), |op, _| {
            calls.push(op);
            op != NIM_SETVERSION && (op != NIM_ADD || added)
        }));
        let mut expected = vec![NIM_ADD];
        if !added {
            expected.push(NIM_MODIFY);
        }
        expected.extend([NIM_SETVERSION, NIM_DELETE]);
        assert_eq!(calls, expected);
    }
}

/// Changes an icon's image and tooltip.
pub fn modify(hwnd: HWND, id: u32, icon: HICON, tip: &str) -> bool {
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data(hwnd, id, icon, tip)) }.as_bool()
}

/// Changes only an icon's image, leaving a tooltip that is open alone.
pub fn set_image(hwnd: HWND, id: u32, icon: HICON) -> bool {
    let data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: id,
        uFlags: NIF_ICON | NIF_SHOWTIP,
        hIcon: icon,
        ..Default::default()
    };
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool()
}

/// An icon made while running, destroyed when dropped.
pub struct DrawnIcon(HICON);

impl DrawnIcon {
    /// Makes an icon from the contents of an icon resource.
    pub fn new(image: &[u8]) -> Option<Self> {
        const VERSION: u32 = 0x0003_0000; // the only one there is
        unsafe { CreateIconFromResourceEx(image, true, VERSION, 0, 0, LR_DEFAULTCOLOR) }.ok().map(Self)
    }

    pub fn handle(&self) -> HICON {
        self.0
    }
}

impl Drop for DrawnIcon {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

#[test]
fn windows_accepts_drawn_frames_at_their_own_size() {
    use crate::{animation::frame, model::Button};
    use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};
    for button in Button::TRAY_ORDER {
        for size in [12, 16, 20, 24, 28, 32, 40, 48] {
            let icon = DrawnIcon::new(&frame(button, true, 0.5, size, false)).expect("a valid icon");
            let mut info = ICONINFO::default();
            let mut color = BITMAP::default();
            unsafe {
                GetIconInfo(icon.handle(), &mut info).unwrap();
                let bytes = size_of::<BITMAP>() as i32;
                assert_eq!(GetObjectW(info.hbmColor.into(), bytes, Some((&raw mut color).cast())), bytes);
                let _ = DeleteObject(info.hbmColor.into());
                let _ = DeleteObject(info.hbmMask.into());
            }
            assert_eq!((color.bmWidth, color.bmHeight, color.bmBitsPixel), (size as i32, size as i32, 32));
        }
    }
}

pub fn remove(hwnd: HWND, id: u32) {
    let data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: id,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
}
