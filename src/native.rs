//! Windows and message loop. All application state lives on the UI thread.
//! Win32 may re-enter the window procedure while a native dialog is open.
use crate::{
    app::App,
    desktop,
    frame::{Area, Point},
    paint::Pos,
    resident,
    shell::TRAY_MESSAGE,
    storage::Theme,
    ui::{PANEL_HEIGHT, PANEL_WIDTH},
};
use anyhow::Result;
use std::cell::RefCell;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, w},
};

const CLASS: PCWSTR = w!("SimpleScreenshot.Session.9CCAC5A2");
const NAME: PCWSTR = w!("SimpleScreenshot");
// MAKEINTRESOURCEW(1) selects the icon group from app.rc.
const ICON: PCWSTR = PCWSTR(std::ptr::without_provenance(1));
pub const SHOW_PANEL: u32 = WM_APP + 2;
pub const MOUSE_LEAVE: u32 = 0x02a3; // WM_MOUSELEAVE
pub const MK_SHIFT: usize = 0x0004; // Shift state carried by WM_MOUSEMOVE
thread_local! {
    pub(crate) static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

pub struct Windows {
    pub panel: HWND,
    pub editor: HWND,
    pub picker: HWND,
}

pub fn icon(instance: HINSTANCE, metric: SYSTEM_METRICS_INDEX) -> Result<HICON> {
    unsafe {
        let pixels = GetSystemMetrics(metric);
        let handle = LoadImageW(Some(instance), ICON, IMAGE_ICON, pixels, pixels, LR_SHARED)?;
        Ok(HICON(handle.0))
    }
}

impl Windows {
    pub fn create() -> Result<Self> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                hIcon: icon(instance, SM_CXICON)?,
                hIconSm: icon(instance, SM_CXSMICON)?,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            };
            if RegisterClassExW(&class) == 0 {
                return Err(windows::core::Error::from_thread().into());
            }
            let create = |title: PCWSTR, style, extra| {
                CreateWindowExW(
                    extra,
                    CLASS,
                    title,
                    style,
                    0,
                    0,
                    320,
                    240,
                    None,
                    None,
                    Some(instance),
                    None,
                )
            };
            let panel = create(
                NAME,
                WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                WS_EX_APPWINDOW,
            )?;
            let editor = create(
                w!("Edit capture — SimpleScreenshot"),
                WS_OVERLAPPEDWINDOW,
                WS_EX_APPWINDOW,
            )?;
            let picker = create(
                w!("Select capture"),
                WS_POPUP,
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            )?;
            for hwnd in [panel, editor, picker] {
                // A fading-out utility window should never appear in a capture.
                dwm_attribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, 1);
            }
            dwm_attribute(picker, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0);
            let windows = Self {
                panel,
                editor,
                picker,
            };
            center(panel, PANEL_WIDTH, PANEL_HEIGHT)?;
            Ok(windows)
        }
    }

    pub fn set_theme(&self, theme: Theme) {
        for hwnd in [self.panel, self.editor] {
            dwm_attribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                i32::from(theme == Theme::Dark),
            );
            dwm_attribute(hwnd, DWMWA_CAPTION_COLOR, theme.caption());
        }
    }

    pub fn show_editor(&self, label: &str) -> Result<()> {
        unsafe {
            SetWindowTextW(
                self.editor,
                &HSTRING::from(format!("{label} — SimpleScreenshot")),
            )?;
        }
        if !unsafe { IsZoomed(self.editor) }.as_bool() {
            center(self.editor, 1160, 810)?;
        }
        show(self.editor);
        Ok(())
    }

    pub fn show_picker(&self, r: Area) -> Result<()> {
        unsafe {
            SetWindowPos(
                self.picker,
                Some(HWND_TOPMOST),
                r.x,
                r.y,
                r.w,
                r.h,
                SWP_NOACTIVATE,
            )?;
        }
        show(self.picker);
        Ok(())
    }

    pub fn scale(&self, hwnd: HWND) -> f32 {
        if hwnd == self.picker {
            return 1.;
        }
        if hwnd == self.panel
            && let Ok(area) = client(hwnd)
            && area.w > 0
            && area.h > 0
        {
            return (area.w as f32 / PANEL_WIDTH as f32).min(area.h as f32 / PANEL_HEIGHT as f32);
        }
        let dpi = dpi_scale(hwnd);
        if hwnd == self.editor
            && let Ok(area) = client(hwnd)
            && area.w > 0
            && area.h > 0
        {
            return dpi.min(area.w as f32 / 540.).min(area.h as f32 / 290.);
        }
        dpi
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        unsafe {
            for hwnd in [self.picker, self.editor, self.panel] {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

fn dwm_attribute(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE, value: i32) {
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            attribute,
            (&raw const value).cast(),
            size_of::<i32>() as u32,
        );
    }
}

fn center(hwnd: HWND, width: i32, height: i32) -> Result<()> {
    let point = desktop::cursor().unwrap_or_default();
    let work = Area::from(desktop::monitor(point)?.rcWork);
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: point.x,
                y: point.y,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut dpi = GetDpiForSystem();
        let mut y_dpi = 0;
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y_dpi);
        let scale = dpi as f32 / 96.;
        let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let extra = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        let mut frame = RECT::default();
        AdjustWindowRectExForDpi(&mut frame, style, false, extra, dpi)?;
        let frame = Area::from(frame);
        let available = (work.h - frame.h - 16) as f32 / height as f32;
        let width_scale = (work.w - frame.w - 16) as f32 / width as f32;
        let (w, h) = if style.contains(WS_THICKFRAME) {
            (
                (width as f32 * scale) as i32,
                (height as f32 * scale) as i32,
            )
        } else {
            let fit = scale.min(available).min(width_scale);
            (
                (width as f32 * fit).round() as i32,
                (height as f32 * fit).round() as i32,
            )
        };
        let w = (w + frame.w).min(work.w - 16);
        let h = (h + frame.h).min(work.h - 16);
        SetWindowPos(
            hwnd,
            None,
            work.x + (work.w - w) / 2,
            work.y + (work.h - h) / 2,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )?;
    }
    Ok(())
}

pub fn client(hwnd: HWND) -> Result<Area> {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut r)?;
    }
    Ok(r.into())
}

pub fn dpi_scale(hwnd: HWND) -> f32 {
    (unsafe { GetDpiForWindow(hwnd) }.max(96) as f32) / 96.
}

pub fn monitor_scale(point: Point) -> f32 {
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: point.x,
                y: point.y,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut dpi = GetDpiForSystem();
        let mut y_dpi = 0;
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y_dpi);
        dpi.max(96) as f32 / 96.
    }
}

pub fn show(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(
            hwnd,
            if IsIconic(hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
    }
    redraw(hwnd);
}

pub fn hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

pub fn redraw(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub fn unpack(value: isize) -> Point {
    Point::new(value as i16 as i32, (value >> 16) as i16 as i32)
}

pub fn mouse(hwnd: HWND) -> Result<Point> {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p)?;
        ScreenToClient(hwnd, &mut p).ok()?;
    }
    Ok(Point::new(p.x, p.y))
}

pub fn position_pointer(hwnd: HWND, point: Point) -> Result<()> {
    let mut pos = POINT {
        x: point.x,
        y: point.y,
    };
    unsafe {
        ClientToScreen(hwnd, &mut pos).ok()?;
        SetCursorPos(pos.x, pos.y)?;
    }
    Ok(())
}

pub fn screen_pos(hwnd: HWND, pos: Pos, scale: f32) -> Result<Point> {
    let mut p = POINT {
        x: (pos.0 * scale).round() as i32,
        y: (pos.1 * scale).round() as i32,
    };
    unsafe {
        ClientToScreen(hwnd, &mut p).ok()?;
    }
    Ok(Point::new(p.x, p.y))
}

pub fn key_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

pub fn release_mouse() {
    unsafe {
        if !GetCapture().is_invalid() {
            let _ = ReleaseCapture();
        }
    }
}

pub fn track_mouse(hwnd: HWND) {
    let mut request = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        ..Default::default()
    };
    unsafe {
        let _ = TrackMouseEvent(&mut request);
    }
}

pub fn set_cursor(name: PCWSTR) {
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, name) {
            SetCursor(Some(cursor));
        }
    }
}

pub fn paint(hwnd: HWND, draw: impl FnOnce(HDC, Area) -> Result<()>) -> Result<()> {
    let area = client(hwnd)?;
    let mut state = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut state) };
    let result = if area.w > 0 && area.h > 0 && !dc.is_invalid() {
        draw(dc, area)
    } else {
        Ok(())
    };
    unsafe {
        let _ = EndPaint(hwnd, &state);
    }
    result
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_GETMINMAXINFO
            if unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & WS_THICKFRAME.0 != 0 =>
        {
            // Windows provides a valid writable MINMAXINFO for this message.
            let info = unsafe { &mut *(lp.0 as *mut MINMAXINFO) };
            let dpi = dpi_scale(hwnd);
            info.ptMinTrackSize = POINT {
                x: (560. * dpi) as i32,
                y: (340. * dpi) as i32,
            };
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            // The picker spans the entire virtual desktop in physical pixels.
            if unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & WS_POPUP.0 == 0 {
                let r = Area::from(unsafe { *(lp.0 as *const RECT) });
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
            }
            redraw(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    // Never form aliased mutable references across re-entrant Win32 calls.
    // DefWindowProc handles nested non-client and native modal messages.
    let response = APP.with(|slot| {
        let mut state = slot.try_borrow_mut().ok()?;
        let app = state.as_mut()?;
        match app.handle(hwnd, msg, wp, lp) {
            Ok(reply) => reply,
            Err(error) => {
                app.report_error(hwnd, msg, &error);
                Some(LRESULT(0))
            }
        }
    });
    response.unwrap_or_else(|| {
        if msg == WM_CLOSE {
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    })
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new(resident::SESSION_ARG)) {
        return resident::run();
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let result = message_loop();
    APP.with(|slot| slot.take());
    unsafe {
        CoUninitialize();
    }
    result
}

fn message_loop() -> Result<()> {
    let windows = Windows::create()?;
    let panel = windows.panel;
    let app = App::new(windows, crate::storage::Settings::file()?, resident::attach)?;
    APP.with(|slot| slot.replace(Some(app)));
    let mut msg = MSG::default();
    let mut started = false;
    loop {
        // Drain queued clicks before exiting. PeekMessage also dispatches sent
        // messages (such as a synchronous WM_CLOSE) even when it returns false.
        if unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message == WM_QUIT {
                return Ok(());
            }
            started |=
                msg.hwnd == panel && matches!(msg.message, SHOW_PANEL | WM_HOTKEY | TRAY_MESSAGE);
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        } else if started
            && let Some((host, delay, quit)) = APP.with(|slot| slot.borrow().as_ref()?.finished())
        {
            return resident::detach(host, panel, delay, quit);
        } else {
            unsafe { WaitMessage()? }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_mouse_values_survive_packing() {
        assert_eq!(unpack(0xfff0_8001_u32 as isize), Point::new(-32767, -16));
    }
}
