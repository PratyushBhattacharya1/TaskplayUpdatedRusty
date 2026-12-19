//! Registry access: settings, the "start with Windows" entry, and the system
//! theme.

use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_DWORD, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, w};

use super::util::wide;
use crate::settings::{RawValue, Store};

const SETTINGS_KEY: PCWSTR = w!(r"SOFTWARE\Taskplay");
const RUN_KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run");
const RUN_VALUE: PCWSTR = w!("Taskplay");
const PERSONALIZE_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const CURRENT_VERSION_KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");

/// `HKEY_CURRENT_USER\SOFTWARE\Taskplay`.
pub struct SettingsStore;

impl Store for SettingsStore {
    fn get(&self, name: &str) -> Option<RawValue> {
        read(HKEY_CURRENT_USER, SETTINGS_KEY, PCWSTR(wide(name).as_ptr()))
    }

    fn set(&mut self, name: &str, value: RawValue) -> io::Result<()> {
        let name = wide(name);
        let name = PCWSTR(name.as_ptr());
        match value {
            RawValue::Dword(n) => write(HKEY_CURRENT_USER, SETTINGS_KEY, name, REG_DWORD, &n.to_ne_bytes()),
            RawValue::Text(text) => write_text(HKEY_CURRENT_USER, SETTINGS_KEY, name, &wide(&text)),
        }
    }
}

/// Whether the taskbar uses the light theme (Windows 11's default; Windows
/// 10's is dark).
pub fn system_uses_light_theme() -> bool {
    read_dword(HKEY_CURRENT_USER, PERSONALIZE_KEY, w!("SystemUsesLightTheme")).is_some_and(|v| v != 0)
}

/// Whether apps are set to use the light theme.
pub fn apps_use_light_theme() -> bool {
    read_dword(HKEY_CURRENT_USER, PERSONALIZE_KEY, w!("AppsUseLightTheme")).is_none_or(|v| v != 0)
}

/// The Windows build number, e.g. 19045 or 22631; 0 if unknown.
pub fn windows_build() -> u32 {
    match read(HKEY_LOCAL_MACHINE, CURRENT_VERSION_KEY, w!("CurrentBuildNumber")) {
        Some(RawValue::Text(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

pub fn start_with_windows() -> bool {
    read(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE).is_some()
}

/// Adds or removes Taskplay's entry under `...\CurrentVersion\Run`.
pub fn set_start_with_windows(enabled: bool) -> io::Result<()> {
    if enabled {
        let exe = std::env::current_exe()?;
        let command: Vec<u16> = Some(u16::from(b'"'))
            .into_iter()
            .chain(exe.as_os_str().encode_wide())
            .chain([u16::from(b'"'), 0])
            .collect();
        write_text(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, &command)
    } else {
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            error => Err(to_io(error)),
        }
    }
}

fn read_dword(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<u32> {
    match read(root, key, name)? {
        RawValue::Dword(n) => Some(n),
        RawValue::Text(_) => None,
    }
}

/// Reads a `REG_DWORD` or `REG_SZ` value.
fn read(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<RawValue> {
    let flags = RRF_RT_REG_DWORD | RRF_RT_REG_SZ;
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let status = unsafe { RegGetValueW(root, key, name, flags, Some(&mut kind), None, Some(&mut size)) };
    if status != ERROR_SUCCESS {
        return None;
    }

    if kind == REG_DWORD {
        let mut value = 0u32;
        let mut size = 4u32;
        let data = (&raw mut value).cast::<c_void>();
        let status =
            unsafe { RegGetValueW(root, key, name, RRF_RT_REG_DWORD, None, Some(data), Some(&mut size)) };
        (status == ERROR_SUCCESS).then_some(RawValue::Dword(value))
    } else {
        // `size` is in bytes and includes the terminating NUL; leave room in
        // case the value grew in between the two calls.
        let mut buffer = vec![0u16; size as usize / 2 + 64];
        let mut size = (buffer.len() * 2) as u32;
        let data = buffer.as_mut_ptr().cast::<c_void>();
        let status =
            unsafe { RegGetValueW(root, key, name, RRF_RT_REG_SZ, None, Some(data), Some(&mut size)) };
        if status != ERROR_SUCCESS {
            return None;
        }
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        Some(RawValue::Text(String::from_utf16_lossy(&buffer[..len])))
    }
}

/// Writes a NUL-terminated UTF-16 string as `REG_SZ`.
fn write_text(root: HKEY, key: PCWSTR, name: PCWSTR, text: &[u16]) -> io::Result<()> {
    let bytes: Vec<u8> = text.iter().flat_map(|unit| unit.to_ne_bytes()).collect();
    write(root, key, name, REG_SZ, &bytes)
}

/// Writes a value, creating the key if needed.
fn write(root: HKEY, key: PCWSTR, name: PCWSTR, kind: REG_VALUE_TYPE, data: &[u8]) -> io::Result<()> {
    let status =
        unsafe { RegSetKeyValueW(root, key, name, kind.0, Some(data.as_ptr().cast()), data.len() as u32) };
    if status == ERROR_SUCCESS { Ok(()) } else { Err(to_io(status)) }
}

fn to_io(error: WIN32_ERROR) -> io::Error {
    io::Error::from_raw_os_error(error.0 as i32)
}
