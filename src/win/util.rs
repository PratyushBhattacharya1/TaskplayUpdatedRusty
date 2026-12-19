//! Small helpers for Win32 calls.

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;
use windows::core::PCWSTR;

/// A NUL-terminated UTF-16 copy of `s`.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Copies `s` into a fixed-size UTF-16 buffer, truncating so a NUL always fits.
pub fn copy_wide(dst: &mut [u16], s: &str) {
    let room = dst.len().saturating_sub(1);
    let mut len = 0;
    for (slot, unit) in dst.iter_mut().zip(s.encode_utf16().take(room)) {
        *slot = unit;
        len += 1;
    }
    // Track titles can contain emoji. Don't split a surrogate pair at the
    // shell's tooltip length limit.
    if len > 0 && (0xd800..=0xdbff).contains(&dst[len - 1]) {
        len -= 1;
    }
    if let Some(end) = dst.get_mut(len) {
        *end = 0;
    }
}

#[test]
fn truncated_tooltip_ends_on_a_character_boundary() {
    let mut dst = [0; 3];
    copy_wide(&mut dst, "a🎧");
    assert_eq!(&dst[..2], &[97, 0]);
}

/// `MAKEINTRESOURCE`.
pub fn int_resource(id: u16) -> PCWSTR {
    PCWSTR(usize::from(id) as *const u16)
}

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

pub fn loword(value: usize) -> u32 {
    (value & 0xFFFF) as u32
}

pub fn hiword(value: usize) -> u32 {
    ((value >> 16) & 0xFFFF) as u32
}

/// `GET_X_LPARAM`: the signed low word.
pub fn signed_x(value: usize) -> i32 {
    i32::from(value as u16 as i16)
}

/// `GET_Y_LPARAM`: the signed high word.
pub fn signed_y(value: usize) -> i32 {
    i32::from((value >> 16) as u16 as i16)
}

/// Converts device-independent pixels (96 DPI) to pixels at `dpi`.
pub fn scale(dips: i32, dpi: u32) -> i32 {
    let dpi = i64::from(dpi);
    ((i64::from(dips) * dpi + 48) / 96) as i32
}

/// The text of a window or control.
pub fn window_text(hwnd: HWND) -> Vec<u16> {
    let mut buffer = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    buffer[..len.max(0) as usize].to_vec()
}
