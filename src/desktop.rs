use crate::frame::{Area, Frame, Point};
use anyhow::{Context, Result, ensure};
use std::ffi::c_void;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::*,
        },
        UI::WindowsAndMessaging::*,
    },
    core::BOOL,
};

impl From<RECT> for Area {
    fn from(rect: RECT) -> Self {
        Self::new(
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        )
    }
}

impl From<Area> for RECT {
    fn from(a: Area) -> Self {
        Self {
            left: a.x,
            top: a.y,
            right: a.right(),
            bottom: a.bottom(),
        }
    }
}

pub fn cursor() -> Result<Point> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt)? };
    Ok(Point::new(pt.x, pt.y))
}

pub fn virtual_screen() -> Area {
    unsafe {
        Area::new(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

pub fn monitor(point: Point) -> Result<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let handle = MonitorFromPoint(
            POINT {
                x: point.x,
                y: point.y,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        GetMonitorInfoW(handle, &mut info).ok()?;
    }
    Ok(info)
}

/// A top-down bitmap selected into its own memory DC. The bits remain valid
/// until the bitmap is deselected and deleted at drop.
pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut c_void,
    w: i32,
    h: i32,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Self> {
        let len = Frame::byte_len(w, h)?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let mut surface = Self {
                dc,
                bitmap,
                old: HGDIOBJ::default(),
                bits,
                w,
                h,
            };
            ensure!(
                !dc.is_invalid() && !bits.is_null(),
                "Could not allocate a bitmap"
            );
            // A virtual desktop can have gaps between displays. Initialize
            // the entire DIB, including pixels a device may leave untouched.
            std::ptr::write_bytes(bits.cast::<u8>(), 0, len);
            surface.old = SelectObject(dc, bitmap.into());
            ensure!(!surface.old.is_invalid(), "Could not select the bitmap");
            Ok(surface)
        }
    }

    pub fn frame(&self) -> Result<Frame> {
        let len = Frame::byte_len(self.w, self.h)?;
        // The DIB above is 32-bit and top-down so each scan line is exactly 4*w.
        let pixels = unsafe {
            GdiFlush().ok()?;
            std::slice::from_raw_parts(self.bits.cast::<u8>(), len).to_vec()
        };
        Frame::from_bgra(self.w, self.h, pixels)
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_invalid() {
                SelectObject(self.dc, self.old);
            }
            let _ = DeleteObject(self.bitmap.into());
            if !self.dc.is_invalid() {
                let _ = DeleteDC(self.dc);
            }
        }
    }
}

pub fn snapshot(area: Area) -> Result<Frame> {
    let surface = Surface::new(area.w, area.h)?;
    unsafe {
        let source = GetDC(None);
        ensure!(!source.is_invalid(), "Cannot access the Windows desktop");
        let copy = BitBlt(
            surface.dc,
            0,
            0,
            area.w,
            area.h,
            Some(source),
            area.x,
            area.y,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(None, source);
        copy.context("Could not copy the screen")?;
    }
    surface.frame()
}

#[derive(Clone, Debug)]
pub struct WindowTarget {
    pub handle: isize,
    pub process: u32,
    pub bounds: Area,
    pub title: String,
}

impl WindowTarget {
    pub fn hwnd(&self) -> Result<HWND> {
        let hwnd = HWND(self.handle as *mut _);
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            ensure!(
                pid == self.process && IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool(),
                "The chosen window is no longer available"
            );
        }
        Ok(hwnd)
    }
}

fn describe_window(hwnd: HWND) -> Option<WindowTarget> {
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut process));
        if process == 0
            || process == std::process::id()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TRANSPARENT.0 as isize != 0
        {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of_val(&cloaked) as u32,
        );
        if cloaked != 0 {
            return None;
        }
        let mut class = [0; 128];
        let count = GetClassNameW(hwnd, &mut class);
        let class = String::from_utf16_lossy(&class[..count as usize]);
        if matches!(
            class.as_str(),
            "WorkerW" | "Progman" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "tooltips_class32"
        ) {
            return None;
        }
        let mut rect = RECT::default();
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size_of_val(&rect) as u32,
        )
        .is_err()
        {
            GetWindowRect(hwnd, &mut rect).ok()?;
        }
        let bounds = Area::from(rect);
        bounds.intersection(virtual_screen())?;
        let mut text = [0; 512];
        let len = GetWindowTextW(hwnd, &mut text);
        let title = if len > 0 {
            String::from_utf16_lossy(&text[..len as usize])
        } else {
            class
        };
        Some(WindowTarget {
            handle: hwnd.0 as isize,
            process,
            bounds,
            title,
        })
    }
}

/// EnumWindows returns front-to-back, so the first hit is the window the
/// pointer was over before the frozen selection overlay appeared.
pub fn windows() -> Result<Vec<WindowTarget>> {
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        if let Some(target) = describe_window(hwnd) {
            // EnumWindows calls synchronously, with our live Vec as LPARAM.
            unsafe { &mut *(data.0 as *mut Vec<WindowTarget>) }.push(target);
        }
        BOOL(1)
    }
    let mut targets = Vec::new();
    unsafe {
        EnumWindows(Some(collect), LPARAM((&raw mut targets) as isize))?;
    }
    Ok(targets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::COLORREF;

    #[test]
    fn gdi_capture_uses_top_down_rows_and_bgra() {
        let surface = Surface::new(8, 3).unwrap();
        unsafe {
            assert_eq!(SetPixel(surface.dc, 0, 0, COLORREF(0x302010)).0, 0x302010);
            assert_eq!(SetPixel(surface.dc, 7, 2, COLORREF(0xff00ff)).0, 0xff00ff);
        }
        let frame = surface.frame().unwrap();
        assert_eq!(&frame.pixels()[..4], &[0x30, 0x20, 0x10, 0xff]);
        assert_eq!(&frame.pixels()[4..8], &[0, 0, 0, 255]);
        assert_eq!(&frame.pixels()[92..], &[0xff, 0, 0xff, 0xff]);
    }
}
