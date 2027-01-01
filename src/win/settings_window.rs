//! The settings window: a plain Win32 window with standard controls, laid out
//! in device-independent pixels and rescaled when it moves between monitors
//! with different DPI. It follows the light/dark app mode.

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BACKGROUND_MODE, CreateFontIndirectW, CreateSolidBrush, DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, DeleteObject, DrawFocusRect, DrawTextW, FW_SEMIBOLD, FillRect, GetDC, GetMonitorInfoW,
    GetTextExtentPoint32W, HBRUSH, HDC, HFONT, HMONITOR, InvalidateRect, LOGFONTW, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MonitorFromPoint, MonitorFromRect, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE,
    RedrawWindow, ReleaseDC, SelectObject, SetBkColor, SetBkMode, SetTextColor,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    BP_CHECKBOX, CBS_CHECKEDDISABLED, CBS_CHECKEDHOT, CBS_CHECKEDNORMAL, CBS_CHECKEDPRESSED,
    CBS_UNCHECKEDDISABLED, CBS_UNCHECKEDHOT, CBS_UNCHECKEDNORMAL, CBS_UNCHECKEDPRESSED, CDDS_PREPAINT,
    CDIS_DISABLED, CDIS_HOT, CDIS_SELECTED, CDRF_DODEFAULT, CDRF_SKIPDEFAULT, CloseThemeData, DRAWITEMSTRUCT,
    DrawThemeBackground, EM_SETLIMITTEXT, GetThemePartSize, LoadIconWithScaleDown, NM_CUSTOMDRAW,
    NMCUSTOMDRAW, NMHDR, ODS_FOCUS, ODS_NOFOCUSRECT, OpenThemeData, SetWindowTheme, TS_DRAW, UDM_SETBUDDY,
    UDM_SETPOS32, UDM_SETRANGE32, UDS_ALIGNRIGHT, UDS_ARROWKEYS, UDS_HOTTRACK, UDS_NOTHOUSANDS,
    UDS_SETBUDDYINT, UPDOWN_CLASS,
};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SystemParametersInfoForDpi,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_OWNERDRAW, BS_PUSHBUTTON,
    CreateWindowExW, DC_HASDEFID, DM_GETDEFID, DefWindowProcW, DestroyWindow, ES_AUTOHSCROLL, ES_NUMBER,
    GetClientRect, GetCursorPos, GetSystemMetrics, HMENU, IDC_ARROW, IDC_HAND, IDCANCEL, IDOK, IsChild,
    IsDialogMessageW, LoadCursorW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, NONCLIENTMETRICSW, PostMessageW,
    RegisterClassExW, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SPI_GETNONCLIENTMETRICS, SW_SHOWNORMAL,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SendMessageW, SetCursor, SetForegroundWindow, SetWindowPos,
    ShowWindow, UISF_HIDEFOCUS, WA_INACTIVE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_CLOSE,
    WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM,
    WM_ERASEBKGND, WM_GETFONT, WM_NOTIFY, WM_QUERYUISTATE, WM_SETCURSOR, WM_SETFONT, WM_SETTINGCHANGE,
    WM_SYSCOLORCHANGE, WM_THEMECHANGED, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_EX_CLIENTEDGE,
    WS_EX_CONTROLPARENT, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::{PCWSTR, w};

use super::app::WM_SETTINGS_SAVED;
use super::registry::{self, SettingsStore};
use super::theme::{self, Palette};
use super::util::{hiword, int_resource, loword, scale, wide, window_text};
use crate::resources::APP_ICON;
use crate::settings::{PAUSE_AFTER_CLICK_MS, SYNC_INTERVAL_MS, Settings, parse_ms_field};

const CLASS_NAME: PCWSTR = w!("TaskplaySettingsWindow");
const PROJECT_URL: PCWSTR = w!("https://github.com/PratyushBhattacharya1/TaskplayUpdatedRusty");

// Static control styles (defined in a module this crate doesn't otherwise need).
const SS_LEFT: u32 = 0x0;
const SS_NOPREFIX: u32 = 0x80;

const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0);
const EX_STYLE: WINDOW_EX_STYLE = WS_EX_CONTROLPARENT;

// Control IDs. IDOK and IDCANCEL are the OK and Cancel buttons.
const ID_GENERAL: i32 = 100;
const ID_START_WITH_WINDOWS: i32 = 101;
const ID_DARK_ICONS: i32 = 102;
const ID_SHOW_NEXT: i32 = 103;
const ID_SHOW_PREVIOUS: i32 = 104;
const ID_HIDE_SKIP_WHILE_PAUSED: i32 = 105;
const ID_ANIMATE_ICONS: i32 = 106;
const ID_SYNC_HEADER: i32 = 110;
const ID_SYNC: i32 = 111;
const ID_INTERVAL_LABEL: i32 = 112;
const ID_INTERVAL: i32 = 113;
const ID_INTERVAL_SPIN: i32 = 114;
const ID_PAUSE_LABEL: i32 = 115;
const ID_PAUSE: i32 = 116;
const ID_PAUSE_SPIN: i32 = 117;
const ID_ABOUT: i32 = 120;
const ID_VERSION: i32 = 121;
const ID_LINK: i32 = 124;
const ID_SOURCES: i32 = 130;
const ID_SWITCHING: i32 = 131;
const ID_HIDE_SINGLE: i32 = 132;
const ID_HANDOFF: i32 = 133;
const ID_SHOW_METADATA: i32 = 134;
const ID_HIDE_UNSUPPORTED: i32 = 135;

// Layout, in device-independent pixels.
const WIDTH: i32 = 380;
const MARGIN: i32 = 18;
const INNER_WIDTH: i32 = WIDTH - 2 * MARGIN;
const FIELD_WIDTH: i32 = 80;
const FIELD_HEIGHT: i32 = 24;
const SPIN_WIDTH: i32 = 18;
const BUTTON_WIDTH: i32 = 88;
const BUTTON_HEIGHT: i32 = 26;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Header,
    Text,
    Check,
    Number,
    Spin,
    Link,
    Button,
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

const fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect { x, y, width, height }
}

struct ControlSpec {
    id: i32,
    kind: Kind,
    text: String,
    rect: Rect,
}

/// Builds the control list top to bottom.
struct Layout {
    specs: Vec<ControlSpec>,
    y: i32,
}

impl Layout {
    fn build() -> Layout {
        let mut l = Layout { specs: Vec::new(), y: 12 };
        l.header(ID_GENERAL, "General");
        l.check(ID_START_WITH_WINDOWS, "Start Taskplay with Windows");
        l.check(ID_DARK_ICONS, "Dark taskbar icons");
        l.check(ID_ANIMATE_ICONS, "Animate icons");
        l.check(ID_SHOW_NEXT, "Show next song button");
        l.check(ID_SHOW_PREVIOUS, "Show previous song button");
        l.check(ID_HIDE_SKIP_WHILE_PAUSED, "Hide song change buttons while paused");
        l.y += 10;
        l.header(ID_SYNC_HEADER, "Playback sync");
        l.check(ID_SYNC, "Enable playback state sync");
        l.y += 4;
        l.number(ID_INTERVAL_LABEL, ID_INTERVAL, ID_INTERVAL_SPIN, "Playback check interval (ms)");
        l.number(ID_PAUSE_LABEL, ID_PAUSE, ID_PAUSE_SPIN, "Time to pause sync after a click (ms)");
        l.y += 6;
        l.header(ID_SOURCES, "Playback sources");
        l.check(ID_SWITCHING, "Enable playback source switching");
        l.check(ID_HIDE_SINGLE, "Hide switch button for a single source");
        l.check(ID_HANDOFF, "Pause current source and play the new one");
        l.check(ID_SHOW_METADATA, "Show app and track title on hover");
        l.check(ID_HIDE_UNSUPPORTED, "Hide unsupported skip buttons");
        l.y += 6;
        l.header(ID_ABOUT, "About");
        l.text(ID_VERSION, &format!("Taskplay Updated, version {}", env!("CARGO_PKG_VERSION")));
        l.y += 4;
        l.put(ID_LINK, Kind::Link, "Taskplay on GitHub", rect(MARGIN, l.y, 0, 20)); // width is measured
        l.y += 20 + 18;
        let ok_x = WIDTH - MARGIN - 2 * BUTTON_WIDTH - 8;
        l.put(IDOK.0, Kind::Button, "OK", rect(ok_x, l.y, BUTTON_WIDTH, BUTTON_HEIGHT));
        l.put(
            IDCANCEL.0,
            Kind::Button,
            "Cancel",
            rect(WIDTH - MARGIN - BUTTON_WIDTH, l.y, BUTTON_WIDTH, BUTTON_HEIGHT),
        );
        l.y += BUTTON_HEIGHT + 16;
        l
    }

    fn put(&mut self, id: i32, kind: Kind, text: &str, rect: Rect) {
        self.specs.push(ControlSpec { id, kind, text: text.to_owned(), rect });
    }

    fn header(&mut self, id: i32, text: &str) {
        self.put(id, Kind::Header, text, rect(MARGIN, self.y, INNER_WIDTH, 20));
        self.y += 26;
    }

    fn check(&mut self, id: i32, text: &str) {
        self.put(id, Kind::Check, text, rect(MARGIN, self.y, INNER_WIDTH, 20));
        self.y += 24;
    }

    fn text(&mut self, id: i32, text: &str) {
        self.put(id, Kind::Text, text, rect(MARGIN, self.y, INNER_WIDTH, 20));
        self.y += 20;
    }

    /// A label with a number field and its spin buttons on the right.
    fn number(&mut self, label_id: i32, id: i32, spin_id: i32, text: &str) {
        let label_width = INNER_WIDTH - FIELD_WIDTH - 8;
        self.put(label_id, Kind::Text, text, rect(MARGIN, self.y + 3, label_width, 20));
        self.put(id, Kind::Number, "", rect(WIDTH - MARGIN - FIELD_WIDTH, self.y, FIELD_WIDTH, FIELD_HEIGHT));
        self.put(spin_id, Kind::Spin, "", rect(0, 0, 0, 0)); // placed against its field
        self.y += FIELD_HEIGHT + 8;
    }
}

struct Control {
    id: i32,
    kind: Kind,
    hwnd: HWND,
    rect: Rect,
}

#[derive(Clone, Copy, Default)]
struct Fonts {
    normal: HFONT,
    bold: HFONT,
    link: HFONT,
}

impl Fonts {
    /// The system message font (normally Segoe UI 9pt) at `dpi`. It is larger if
    /// the text size in Windows' accessibility settings is.
    fn message(dpi: u32) -> LOGFONTW {
        let mut metrics =
            NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        unsafe {
            let _ = SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                metrics.cbSize,
                Some((&raw mut metrics).cast()),
                0,
                dpi,
            );
        }
        let mut base = metrics.lfMessageFont;
        if base.lfHeight == 0 {
            base.lfHeight = -scale(12, dpi);
            super::util::copy_wide(&mut base.lfFaceName, "Segoe UI");
        }
        base
    }

    fn create(dpi: u32) -> Fonts {
        let base = Fonts::message(dpi);
        let mut bold = base;
        bold.lfWeight = FW_SEMIBOLD.0 as i32;
        let mut link = base;
        link.lfUnderline = 1;
        unsafe {
            Fonts {
                normal: CreateFontIndirectW(&base),
                bold: CreateFontIndirectW(&bold),
                link: CreateFontIndirectW(&link),
            }
        }
    }

    fn delete(self) {
        for font in [self.normal, self.bold, self.link] {
            if !font.is_invalid() {
                unsafe {
                    let _ = DeleteObject(font.into());
                }
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Brushes {
    background: HBRUSH,
    field: HBRUSH,
}

impl Brushes {
    fn create(palette: &Palette) -> Brushes {
        unsafe {
            Brushes {
                background: CreateSolidBrush(palette.background),
                field: CreateSolidBrush(palette.field_background),
            }
        }
    }

    fn delete(self) {
        for brush in [self.background, self.field] {
            if !brush.is_invalid() {
                unsafe {
                    let _ = DeleteObject(brush.into());
                }
            }
        }
    }
}

struct Window {
    hwnd: HWND,
    /// The tray window, told when new settings are saved.
    app: HWND,
    controls: Vec<Control>,
    client_height: i32,
    initial: Settings,
    /// The DPI of the text. Lower than the monitor's if the window wouldn't fit.
    dpi: Cell<u32>,
    fonts: Cell<Fonts>,
    palette: Cell<Palette>,
    brushes: Cell<Brushes>,
    /// The control to give focus back to when the window is reactivated.
    focus: Cell<Option<HWND>>,
}

thread_local! {
    static WINDOW: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) };
}

fn current() -> Option<Rc<Window>> {
    WINDOW.with(|window| window.borrow().clone())
}

/// Opens the settings window, or brings it to the front if it is open.
pub fn open(app: HWND) {
    if let Some(window) = current() {
        unsafe {
            let _ = ShowWindow(window.hwnd, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(window.hwnd);
        }
        return;
    }
    if let Err(error) = create(app) {
        show_error(None, &format!("Taskplay couldn't open its settings.\n\n{error}"));
    }
}

pub fn close() {
    if let Some(window) = current() {
        unsafe {
            let _ = DestroyWindow(window.hwnd);
        }
    }
}

/// Gives the settings window keyboard navigation (Tab, Enter, Esc, ...). Call
/// from the message loop; returns true if the message was handled.
pub fn handle_dialog_message(message: &MSG) -> bool {
    match current() {
        Some(window) => unsafe { IsDialogMessageW(window.hwnd, message) }.as_bool(),
        None => false,
    }
}

fn create(app: HWND) -> windows::core::Result<()> {
    let instance = HINSTANCE::from(unsafe { GetModuleHandleW(None)? });
    register_class(instance)?;

    // Open centred on the monitor with the mouse pointer, which is where the
    // notification area was just clicked.
    let (monitor_dpi, work_area) = unsafe {
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        (dpi, work_area(monitor))
    };
    let layout = Layout::build();
    let dpi = fitting_dpi(layout.y, monitor_dpi, work_area);
    let (width, height) = window_size(layout.y, dpi, monitor_dpi);
    let x = work_area.left + (work_area.right - work_area.left - width) / 2;
    let y = work_area.top + (work_area.bottom - work_area.top - height) / 2;

    let hwnd = unsafe {
        CreateWindowExW(
            EX_STYLE,
            CLASS_NAME,
            w!("Taskplay Settings"),
            STYLE,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        )?
    };

    let mut controls = Vec::with_capacity(layout.specs.len());
    for spec in &layout.specs {
        match create_control(hwnd, instance, spec) {
            Ok(control) => controls.push(control),
            Err(error) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(error);
            }
        }
    }

    let window = Rc::new(Window {
        hwnd,
        app,
        controls,
        client_height: layout.y,
        initial: Settings::load(&mut SettingsStore, registry::system_uses_light_theme()),
        dpi: Cell::new(dpi),
        fonts: Cell::default(),
        palette: Cell::new(Palette::current()),
        brushes: Cell::default(),
        focus: Cell::new(None),
    });
    WINDOW.with(|slot| *slot.borrow_mut() = Some(window.clone()));

    window.apply_dpi();
    window.apply_theme();
    window.load_values();
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(window.control(ID_START_WITH_WINDOWS)));
    }
    Ok(())
}

fn register_class(instance: HINSTANCE) -> windows::core::Result<()> {
    thread_local! {
        static REGISTERED: Cell<bool> = const { Cell::new(false) };
    }
    if REGISTERED.get() {
        return Ok(());
    }
    unsafe {
        let icon =
            |w, h| LoadIconWithScaleDown(Some(instance), int_resource(APP_ICON), w, h).unwrap_or_default();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: icon(GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON)),
            hIconSm: icon(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
    }
    REGISTERED.set(true);
    Ok(())
}

fn create_control(parent: HWND, instance: HINSTANCE, spec: &ControlSpec) -> windows::core::Result<Control> {
    let base = WS_CHILD.0 | WS_VISIBLE.0;
    let tab = base | WS_TABSTOP.0;
    let (class, style, ex_style) = match spec.kind {
        Kind::Header | Kind::Text => (w!("STATIC"), base | SS_LEFT | SS_NOPREFIX, WINDOW_EX_STYLE(0)),
        Kind::Check => (w!("BUTTON"), tab | BS_AUTOCHECKBOX as u32, WINDOW_EX_STYLE(0)),
        Kind::Number => (w!("EDIT"), tab | (ES_NUMBER | ES_AUTOHSCROLL) as u32, WS_EX_CLIENTEDGE),
        Kind::Spin => (
            UPDOWN_CLASS,
            base | UDS_SETBUDDYINT | UDS_ALIGNRIGHT | UDS_ARROWKEYS | UDS_NOTHOUSANDS | UDS_HOTTRACK,
            WINDOW_EX_STYLE(0),
        ),
        Kind::Link => (w!("BUTTON"), tab | BS_OWNERDRAW as u32, WINDOW_EX_STYLE(0)),
        Kind::Button if spec.id == IDOK.0 => {
            (w!("BUTTON"), tab | BS_DEFPUSHBUTTON as u32, WINDOW_EX_STYLE(0))
        }
        Kind::Button => (w!("BUTTON"), tab | BS_PUSHBUTTON as u32, WINDOW_EX_STYLE(0)),
    };
    let text = wide(&spec.text);
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class,
            PCWSTR(text.as_ptr()),
            WINDOW_STYLE(style),
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(spec.id as usize as *mut _)),
            Some(instance),
            None,
        )?
    };
    if spec.kind == Kind::Number {
        unsafe {
            SendMessageW(hwnd, EM_SETLIMITTEXT, Some(WPARAM(5)), None);
        }
    }
    Ok(Control { id: spec.id, kind: spec.kind, hwnd, rect: spec.rect })
}

fn work_area(monitor: HMONITOR) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    info.rcWork
}

/// The DPI to lay out the controls for, so that text at `dpi` fits even if it is
/// enlarged. The layout is made for text that is 12 pixels high at 96 DPI.
fn layout_dpi(dpi: u32) -> u32 {
    dpi.max(Fonts::message(dpi).lfHeight.unsigned_abs() * 96 / 12)
}

/// The outer window size for the layout's client area with text at `dpi`.
fn window_size(client_height: i32, dpi: u32, monitor_dpi: u32) -> (i32, i32) {
    let dpi = layout_dpi(dpi);
    let mut rect = RECT { left: 0, top: 0, right: scale(WIDTH, dpi), bottom: scale(client_height, dpi) };
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut rect, STYLE, false, EX_STYLE, monitor_dpi);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

/// The highest DPI, up to the monitor's, at which the window fits `area`.
fn fitting_dpi(client_height: i32, monitor_dpi: u32, area: RECT) -> u32 {
    let fits = |dpi: &u32| {
        let (width, height) = window_size(client_height, *dpi, monitor_dpi);
        width <= area.right - area.left && height <= area.bottom - area.top
    };
    (1..=monitor_dpi).rev().find(fits).unwrap_or(monitor_dpi)
}

fn show_error(owner: Option<HWND>, text: &str) {
    let text = wide(text);
    unsafe {
        MessageBoxW(owner, PCWSTR(text.as_ptr()), w!("Taskplay"), MB_OK | MB_ICONERROR);
    }
}

extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(window) = current().filter(|window| window.hwnd == hwnd)
        && let Some(result) = window.handle(message, wparam, lparam)
    {
        return result;
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

impl Window {
    /// Handles a message, or returns `None` for the default handling.
    fn handle(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_COMMAND => {
                let (id, code) = (loword(wparam.0) as i32, hiword(wparam.0));
                match id {
                    _ if id == IDOK.0 => self.ok(),
                    _ if id == IDCANCEL.0 => self.close(),
                    ID_SYNC if code == BN_CLICKED => self.update_sync_fields(),
                    ID_SWITCHING if code == BN_CLICKED => {
                        self.update_source_fields();
                        self.update_sync_fields();
                    }
                    ID_LINK if code == BN_CLICKED => unsafe {
                        ShellExecuteW(Some(self.hwnd), w!("open"), PROJECT_URL, None, None, SW_SHOWNORMAL);
                    },
                    _ => return None,
                }
                Some(LRESULT(0))
            }
            // Enter presses OK, unless focus is on another push button or on
            // the link, which the dialog manager doesn't treat as a button.
            DM_GETDEFID => {
                let link_focused = unsafe { GetFocus() } == self.control(ID_LINK);
                let id = if link_focused { ID_LINK } else { IDOK.0 };
                Some(LRESULT(((DC_HASDEFID as isize) << 16) | id as isize))
            }
            WM_CLOSE => {
                self.close();
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => {
                let hdc = HDC(wparam.0 as _);
                let mut rect = RECT::default();
                unsafe {
                    let _ = GetClientRect(self.hwnd, &mut rect);
                    FillRect(hdc, &rect, self.brushes.get().background);
                }
                Some(LRESULT(1))
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                Some(self.static_colors(HDC(wparam.0 as _), HWND(lparam.0 as _)))
            }
            WM_CTLCOLOREDIT => {
                let (palette, hdc) = (self.palette.get(), HDC(wparam.0 as _));
                unsafe {
                    SetTextColor(hdc, palette.field_text);
                    SetBkColor(hdc, palette.field_background);
                }
                Some(LRESULT(self.brushes.get().field.0 as isize))
            }
            WM_NOTIFY => {
                let header = unsafe { &*(lparam.0 as *const NMHDR) };
                let is_check = self.kind_of(header.hwndFrom) == Some(Kind::Check);
                if header.code == NM_CUSTOMDRAW && is_check && self.palette.get().dark {
                    Some(self.draw_check_box(unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) }))
                } else {
                    None
                }
            }
            WM_DRAWITEM => {
                let item = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
                if item.CtlID == ID_LINK as u32 {
                    self.draw_link(item);
                    Some(LRESULT(1))
                } else {
                    None
                }
            }
            WM_SETCURSOR if HWND(wparam.0 as _) == self.control(ID_LINK) => {
                unsafe {
                    if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                        SetCursor(Some(hand));
                    }
                }
                Some(LRESULT(1))
            }
            WM_ACTIVATE => {
                if loword(wparam.0) == WA_INACTIVE {
                    self.focus.set(Some(unsafe { GetFocus() }).filter(|f| !f.is_invalid()));
                    None
                } else {
                    let previous = self.focus.get().filter(|&f| unsafe { IsChild(self.hwnd, f) }.as_bool());
                    let previous = previous?;
                    unsafe {
                        let _ = SetFocus(Some(previous));
                    }
                    Some(LRESULT(0))
                }
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                if Palette::current().dark != self.palette.get().dark || message != WM_SETTINGCHANGE {
                    self.apply_theme();
                }
                None
            }
            WM_DPICHANGED => {
                let suggested = unsafe { &*(lparam.0 as *const RECT) };
                let monitor_dpi = hiword(wparam.0);
                let area = work_area(unsafe { MonitorFromRect(suggested, MONITOR_DEFAULTTONEAREST) });
                self.dpi.set(fitting_dpi(self.client_height, monitor_dpi, area));
                let (width, height) = window_size(self.client_height, self.dpi.get(), monitor_dpi);
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        suggested.left,
                        suggested.top,
                        width,
                        height,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                self.apply_dpi();
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                self.fonts.get().delete();
                self.brushes.get().delete();
                let window = WINDOW.with(|slot| slot.borrow_mut().take());
                drop(window);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn control(&self, id: i32) -> HWND {
        self.controls.iter().find(|c| c.id == id).map(|c| c.hwnd).unwrap_or_default()
    }

    fn kind_of(&self, hwnd: HWND) -> Option<Kind> {
        self.controls.iter().find(|c| c.hwnd == hwnd).map(|c| c.kind)
    }

    fn id_of(&self, hwnd: HWND) -> Option<i32> {
        self.controls.iter().find(|c| c.hwnd == hwnd).map(|c| c.id)
    }

    fn checked(&self, id: i32) -> bool {
        unsafe { SendMessageW(self.control(id), BM_GETCHECK, None, None) }.0 == 1
    }

    fn set_checked(&self, id: i32, checked: bool) {
        unsafe {
            SendMessageW(self.control(id), BM_SETCHECK, Some(WPARAM(checked.into())), None);
        }
    }

    fn field_text(&self, id: i32) -> String {
        String::from_utf16_lossy(&window_text(self.control(id)))
    }

    /// Recreates the fonts and repositions everything for the current DPI.
    fn apply_dpi(&self) {
        let dpi = self.dpi.get();
        let fonts = Fonts::create(dpi);
        for control in &self.controls {
            let font = match control.kind {
                Kind::Header => fonts.bold,
                Kind::Link => fonts.link,
                _ => fonts.normal,
            };
            unsafe {
                SendMessageW(control.hwnd, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            }
        }
        self.fonts.replace(fonts).delete();

        let dpi = layout_dpi(dpi);
        for control in self.controls.iter().filter(|c| c.kind != Kind::Spin) {
            let r = control.rect;
            let width = if control.kind == Kind::Link {
                text_width(control.hwnd, fonts.link) + scale(4, dpi)
            } else {
                scale(r.width, dpi)
            };
            unsafe {
                let _ = SetWindowPos(
                    control.hwnd,
                    None,
                    scale(r.x, dpi),
                    scale(r.y, dpi),
                    width,
                    scale(r.height, dpi),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }

        // Attaching a spin control to its field moves it inside the field's
        // right edge and narrows the field to make room.
        for (spin, field) in [(ID_INTERVAL_SPIN, ID_INTERVAL), (ID_PAUSE_SPIN, ID_PAUSE)] {
            let spin = self.control(spin);
            unsafe {
                let _ = SetWindowPos(
                    spin,
                    None,
                    0,
                    0,
                    scale(SPIN_WIDTH, dpi),
                    scale(FIELD_HEIGHT, dpi),
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE,
                );
                SendMessageW(spin, UDM_SETBUDDY, Some(WPARAM(self.control(field).0 as usize)), None);
            }
        }
    }

    /// Switches between the light and dark look.
    fn apply_theme(&self) {
        let palette = Palette::current();
        self.palette.set(palette);
        self.brushes.replace(Brushes::create(&palette)).delete();
        theme::set_title_bar_dark(self.hwnd, palette.dark);

        for control in &self.controls {
            let theme = match (palette.dark, control.kind) {
                (_, Kind::Header | Kind::Text | Kind::Link) => continue,
                (true, Kind::Number) => w!("DarkMode_CFD"),
                (true, _) => w!("DarkMode_Explorer"),
                (false, _) => PCWSTR::null(),
            };
            unsafe {
                let _ = SetWindowTheme(control.hwnd, theme, PCWSTR::null());
            }
        }
        unsafe {
            let _ = RedrawWindow(
                Some(self.hwnd),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
            );
        }
    }

    fn load_values(&self) {
        let s = self.initial;
        self.set_checked(ID_START_WITH_WINDOWS, registry::start_with_windows());
        self.set_checked(ID_DARK_ICONS, s.dark_icons);
        self.set_checked(ID_ANIMATE_ICONS, s.animate_icons);
        self.set_checked(ID_SHOW_NEXT, s.show_next);
        self.set_checked(ID_SHOW_PREVIOUS, s.show_previous);
        self.set_checked(ID_HIDE_SKIP_WHILE_PAUSED, s.hide_skip_while_paused);
        self.set_checked(ID_SYNC, s.sync_enabled);
        self.set_checked(ID_SWITCHING, s.switching);
        self.set_checked(ID_HIDE_SINGLE, s.hide_single);
        self.set_checked(ID_HANDOFF, s.handoff);
        self.set_checked(ID_SHOW_METADATA, s.show_metadata);
        self.set_checked(ID_HIDE_UNSUPPORTED, s.hide_unsupported);
        self.update_source_fields();
        for (spin, range, value) in [
            (ID_INTERVAL_SPIN, SYNC_INTERVAL_MS, s.sync_interval_ms),
            (ID_PAUSE_SPIN, PAUSE_AFTER_CLICK_MS, s.pause_after_click_ms),
        ] {
            let spin = self.control(spin);
            unsafe {
                let (min, max) = (*range.start() as usize, *range.end() as isize);
                SendMessageW(spin, UDM_SETRANGE32, Some(WPARAM(min)), Some(LPARAM(max)));
                SendMessageW(spin, UDM_SETPOS32, Some(WPARAM(0)), Some(LPARAM(value as isize)));
            }
        }
        self.update_sync_fields();
    }

    fn update_source_fields(&self) {
        let enabled = self.checked(ID_SWITCHING);
        for id in [ID_HIDE_SINGLE, ID_HANDOFF, ID_SHOW_METADATA, ID_HIDE_UNSUPPORTED] {
            unsafe {
                let _ = EnableWindow(self.control(id), enabled);
            }
        }
    }

    fn polling_enabled(&self) -> bool {
        self.checked(ID_SYNC) || self.checked(ID_SWITCHING)
    }

    fn update_sync_fields(&self) {
        let enabled = self.checked(ID_SYNC);
        unsafe {
            for id in [ID_INTERVAL, ID_INTERVAL_SPIN] {
                let _ = EnableWindow(self.control(id), self.polling_enabled());
            }
            for id in [ID_PAUSE, ID_PAUSE_SPIN] {
                let _ = EnableWindow(self.control(id), enabled);
            }
            for id in [ID_INTERVAL_LABEL, ID_PAUSE_LABEL] {
                let _ = InvalidateRect(Some(self.control(id)), None, true);
            }
        }
    }

    fn ok(&self) {
        if let Err(error) = self.save() {
            show_error(Some(self.hwnd), &format!("Taskplay couldn't save its settings.\n\n{error}"));
            return;
        }
        unsafe {
            let _ = PostMessageW(Some(self.app), WM_SETTINGS_SAVED, WPARAM(0), LPARAM(0));
        }
        // Rewritten even if unchanged, so the entry follows the exe if it moved.
        if let Err(error) = registry::set_start_with_windows(self.checked(ID_START_WITH_WINDOWS)) {
            let text =
                "Your settings are saved, but Taskplay couldn't change whether it starts with Windows.";
            show_error(Some(self.hwnd), &format!("{text}\n\n{error}"));
        }
        self.close();
    }

    fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn save(&self) -> io::Result<()> {
        let initial = self.initial;
        let settings = Settings {
            dark_icons: self.checked(ID_DARK_ICONS),
            animate_icons: self.checked(ID_ANIMATE_ICONS),
            show_next: self.checked(ID_SHOW_NEXT),
            show_previous: self.checked(ID_SHOW_PREVIOUS),
            sync_enabled: self.checked(ID_SYNC),
            sync_interval_ms: parse_ms_field(
                &self.field_text(ID_INTERVAL),
                &SYNC_INTERVAL_MS,
                initial.sync_interval_ms,
            ),
            pause_after_click_ms: parse_ms_field(
                &self.field_text(ID_PAUSE),
                &PAUSE_AFTER_CLICK_MS,
                initial.pause_after_click_ms,
            ),
            hide_skip_while_paused: self.checked(ID_HIDE_SKIP_WHILE_PAUSED),
            switching: self.checked(ID_SWITCHING),
            hide_single: self.checked(ID_HIDE_SINGLE),
            handoff: self.checked(ID_HANDOFF),
            show_metadata: self.checked(ID_SHOW_METADATA),
            hide_unsupported: self.checked(ID_HIDE_UNSUPPORTED),
        };
        settings.save(&mut SettingsStore)
    }

    fn static_colors(&self, hdc: HDC, control: HWND) -> LRESULT {
        let (palette, brushes) = (self.palette.get(), self.brushes.get());
        let id = self.id_of(control);
        unsafe {
            if matches!(id, Some(ID_INTERVAL | ID_PAUSE)) {
                // A disabled field.
                SetTextColor(hdc, palette.muted_text);
                SetBkColor(hdc, palette.field_background);
                return LRESULT(brushes.field.0 as isize);
            }
            let muted = match id {
                Some(ID_INTERVAL_LABEL) => !self.polling_enabled(),
                Some(ID_PAUSE_LABEL) => !self.checked(ID_SYNC),
                _ => false,
            };
            SetTextColor(hdc, if muted { palette.muted_text } else { palette.text });
            SetBkColor(hdc, palette.background);
        }
        LRESULT(brushes.background.0 as isize)
    }

    /// Check boxes draw their label in black even with a dark theme, so in dark
    /// mode they are drawn here: the themed box, then the label.
    fn draw_check_box(&self, draw: &NMCUSTOMDRAW) -> LRESULT {
        if draw.dwDrawStage != CDDS_PREPAINT {
            return LRESULT(CDRF_DODEFAULT as isize);
        }
        let (hdc, control, rect) = (draw.hdc, draw.hdr.hwndFrom, draw.rc);
        let (palette, dpi) = (self.palette.get(), self.dpi.get());
        let state = draw.uItemState;
        let disabled = state.contains(CDIS_DISABLED);
        let checked = unsafe { SendMessageW(control, BM_GETCHECK, None, None) }.0 == 1;
        let glyph_state =
            match (checked, disabled, state.contains(CDIS_SELECTED), state.contains(CDIS_HOT)) {
                (false, true, _, _) => CBS_UNCHECKEDDISABLED,
                (false, _, true, _) => CBS_UNCHECKEDPRESSED,
                (false, _, _, true) => CBS_UNCHECKEDHOT,
                (false, _, _, _) => CBS_UNCHECKEDNORMAL,
                (true, true, _, _) => CBS_CHECKEDDISABLED,
                (true, _, true, _) => CBS_CHECKEDPRESSED,
                (true, _, _, true) => CBS_CHECKEDHOT,
                (true, _, _, _) => CBS_CHECKEDNORMAL,
            }
            .0;

        unsafe {
            FillRect(hdc, &rect, self.brushes.get().background);

            let theme = OpenThemeData(Some(control), w!("Button"));
            let mut glyph = SIZE { cx: scale(13, dpi), cy: scale(13, dpi) };
            if !theme.is_invalid()
                && let Ok(size) =
                    GetThemePartSize(theme, Some(hdc), BP_CHECKBOX.0, glyph_state, None, TS_DRAW)
            {
                glyph = size;
            }
            let top = rect.top + (rect.bottom - rect.top - glyph.cy) / 2;
            let glyph_rect =
                RECT { left: rect.left, top, right: rect.left + glyph.cx, bottom: top + glyph.cy };
            if !theme.is_invalid() {
                let _ = DrawThemeBackground(theme, hdc, BP_CHECKBOX.0, glyph_state, &glyph_rect, None);
                let _ = CloseThemeData(theme);
            }

            let font = HFONT(SendMessageW(control, WM_GETFONT, None, None).0 as _);
            let old_font = SelectObject(hdc, font.into());
            SetBkMode(hdc, BACKGROUND_MODE(1)); // TRANSPARENT
            SetTextColor(hdc, if disabled { palette.muted_text } else { palette.text });
            let mut text = window_text(control);
            let mut text_rect = RECT { left: glyph_rect.right + scale(5, dpi), ..rect };
            let format = DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX;
            DrawTextW(hdc, &mut text, &mut text_rect, format);

            // Focus cues are hidden until the keyboard is used.
            let hide_focus =
                SendMessageW(control, WM_QUERYUISTATE, None, None).0 as u32 & UISF_HIDEFOCUS != 0;
            if GetFocus() == control && !hide_focus {
                let mut bounds = text_rect;
                DrawTextW(hdc, &mut text, &mut bounds, format | DT_CALCRECT);
                let height = bounds.bottom - bounds.top;
                bounds.top = rect.top + (rect.bottom - rect.top - height) / 2 - 1;
                bounds.bottom = bounds.top + height + 2;
                bounds.left -= 2;
                bounds.right += 2;
                let _ = DrawFocusRect(hdc, &bounds);
            }
            SelectObject(hdc, old_font);
        }
        LRESULT(CDRF_SKIPDEFAULT as isize)
    }

    fn draw_link(&self, item: &DRAWITEMSTRUCT) {
        let hdc = item.hDC;
        unsafe {
            FillRect(hdc, &item.rcItem, self.brushes.get().background);
            let old_font = SelectObject(hdc, self.fonts.get().link.into());
            SetBkMode(hdc, BACKGROUND_MODE(1)); // TRANSPARENT
            SetTextColor(hdc, self.palette.get().link);
            let mut text = window_text(item.hwndItem);
            let mut rect = item.rcItem;
            DrawTextW(hdc, &mut text, &mut rect, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX);
            let state = item.itemState.0;
            if state & ODS_FOCUS.0 != 0 && state & ODS_NOFOCUSRECT.0 == 0 {
                let _ = DrawFocusRect(hdc, &item.rcItem);
            }
            SelectObject(hdc, old_font);
        }
    }
}

/// The width of a control's text in `font`, in pixels.
fn text_width(control: HWND, font: HFONT) -> i32 {
    let text = window_text(control);
    unsafe {
        let hdc = GetDC(Some(control));
        let old_font = SelectObject(hdc, font.into());
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(hdc, &text, &mut size);
        SelectObject(hdc, old_font);
        ReleaseDC(Some(control), hdc);
        size.cx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_fits_small_screens_with_high_scaling() {
        let client_height = Layout::build().y;
        for (right, bottom, monitor_dpi) in
            [(1920, 1032, 96), (1920, 984, 192), (1366, 696, 144), (1280, 624, 192)]
        {
            let area = RECT { left: 0, top: 0, right, bottom };
            let dpi = fitting_dpi(client_height, monitor_dpi, area);
            let (width, height) = window_size(client_height, dpi, monitor_dpi);
            assert!(width <= right && height <= bottom, "{width}x{height} at {dpi} of {monitor_dpi} DPI");
        }
    }
}
