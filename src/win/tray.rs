//! Notification-area ("system tray") icons.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{HICON, WM_APP};

use super::util::copy_wide;

/// The message the shell sends for mouse and keyboard events on an icon. With
/// `NOTIFYICON_VERSION_4`, `lParam` holds the event in its low word and the
/// icon's ID in its high word, and `wParam` holds the anchor point.
pub const WM_TRAY_CALLBACK: u32 = WM_APP + 1;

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
    let mut data = data(hwnd, id, icon, tip);
    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool();
    // When the shell is busy (for example right after sign-in) NIM_ADD can
    // report failure even though the icon was added, so check by updating it.
    if !added && !modify(hwnd, id, icon, tip) {
        return false;
    }
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    unsafe {
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
    true
}

/// Changes an icon's image and tooltip.
pub fn modify(hwnd: HWND, id: u32, icon: HICON, tip: &str) -> bool {
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data(hwnd, id, icon, tip)) }.as_bool()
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
