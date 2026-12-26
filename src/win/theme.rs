//! Light and dark mode for the context menu and the settings window.
//!
//! Win32 menus and controls have no public dark mode. Like many Win32 apps
//! (Notepad++, Windows Terminal's tray, ...), Taskplay uses the undocumented
//! uxtheme exports that Explorer uses, looked up by ordinal and only on builds
//! where they are known to exist. If they are missing, everything stays light.

use std::sync::OnceLock;

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    COLOR_GRAYTEXT, COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW,
};
use windows::core::{BOOL, PCSTR, w};

use super::registry;
use super::util::rgb;

/// Colours for the settings window.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub background: COLORREF,
    pub text: COLORREF,
    pub muted_text: COLORREF,
    pub link: COLORREF,
    pub field_background: COLORREF,
    pub field_text: COLORREF,
}

impl Palette {
    /// Follows the "app mode" setting. High contrast always uses the system's
    /// own colours.
    pub fn current() -> Palette {
        if use_dark_mode() {
            Palette {
                dark: true,
                background: rgb(32, 32, 32),
                text: rgb(255, 255, 255),
                muted_text: rgb(150, 150, 150),
                link: rgb(96, 205, 255),
                field_background: rgb(45, 45, 45),
                field_text: rgb(255, 255, 255),
            }
        } else {
            let system = |index| COLORREF(unsafe { GetSysColor(index) });
            Palette {
                dark: false,
                background: system(COLOR_WINDOW),
                text: system(COLOR_WINDOWTEXT),
                muted_text: system(COLOR_GRAYTEXT),
                // The Windows 11 light-mode link colour; high contrast themes
                // define their own.
                link: if high_contrast() { system(COLOR_HOTLIGHT) } else { rgb(0, 95, 184) },
                field_background: system(COLOR_WINDOW),
                field_text: system(COLOR_WINDOWTEXT),
            }
        }
    }
}

pub fn use_dark_mode() -> bool {
    dark_mode_api().is_some() && !high_contrast() && !registry::apps_use_light_theme()
}

fn high_contrast() -> bool {
    let mut info = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.cbSize,
            Some((&raw mut info).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && info.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Whether Windows' "Animation effects" setting is on.
pub fn animations_enabled() -> bool {
    let mut enabled = BOOL::from(true);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_err() || enabled.as_bool()
}

/// Makes popup menus match the current app mode. Call at start-up and when the
/// theme changes.
pub fn update_menus() {
    let Some(api) = dark_mode_api() else { return };
    // PreferredAppMode: 2 = ForceDark, 3 = ForceLight.
    let mode = if use_dark_mode() { 2 } else { 3 };
    unsafe {
        (api.set_preferred_app_mode)(mode);
        if let Some(flush_menu_themes) = api.flush_menu_themes {
            flush_menu_themes();
        }
    }
}

/// Dark or light title bar.
pub fn set_title_bar_dark(hwnd: HWND, dark: bool) {
    let value = BOOL::from(dark);
    let set = |attribute: i32| unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(attribute),
            (&raw const value).cast(),
            size_of::<BOOL>() as u32,
        )
    };
    // DWMWA_USE_IMMERSIVE_DARK_MODE is 20 since Windows 10 20H1 and 19 before.
    if set(20).is_err() {
        let _ = set(19);
    }
}

struct DarkModeApi {
    set_preferred_app_mode: unsafe extern "system" fn(i32) -> i32,
    /// Makes menus that were already shown pick up the change.
    flush_menu_themes: Option<unsafe extern "system" fn()>,
}

fn dark_mode_api() -> Option<&'static DarkModeApi> {
    static API: OnceLock<Option<DarkModeApi>> = OnceLock::new();
    API.get_or_init(|| {
        // Ordinal 135 is SetPreferredAppMode from Windows 10 1903 (build 18362) on.
        if registry::windows_build() < 18362 {
            return None;
        }
        unsafe {
            let uxtheme = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let ordinal = |n: usize| GetProcAddress(uxtheme, PCSTR(n as *const u8));
            let set_preferred_app_mode = ordinal(135)?;
            let flush_menu_themes = ordinal(136);
            Some(DarkModeApi {
                set_preferred_app_mode: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(i32) -> i32,
                >(set_preferred_app_mode),
                flush_menu_themes: flush_menu_themes.map(|f| {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn()>(
                        f,
                    )
                }),
            })
        }
    })
    .as_ref()
}
