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
