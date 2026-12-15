use crate::{
    frame::{Frame, Point},
    storage::{APP_NAME, Mode, Shortcuts},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, GlobalFree, HANDLE, HWND, LPARAM, WPARAM},
        System::{Com::*, DataExchange::*, Memory::*, Ole::CF_DIB},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, w},
};

#[cfg(test)]
mod clipboard_test;

pub const TRAY_MESSAGE: u32 = WM_APP + 1;

pub fn error(owner: Option<HWND>, message: &str) {
    unsafe {
        MessageBoxW(
            owner,
            &HSTRING::from(message),
            w!("SimpleScreenshot"),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

pub fn choose_folder(owner: HWND, current: Option<&Path>) -> Result<Option<PathBuf>> {
    unsafe {
        let picker: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        picker.SetOptions(
            picker.GetOptions()?
                | FOS_PICKFOLDERS
                | FOS_FORCEFILESYSTEM
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT,
        )?;
        picker.SetTitle(w!("Choose a screenshot folder"))?;
        if let Some(path) = current
            && let Ok(item) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path), None)
        {
            let _ = picker.SetFolder(&item);
        }
        if let Err(e) = picker.Show(Some(owner)) {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(None);
            }
            return Err(e.into());
        }
        let name = picker.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(name.to_hstring().to_os_string());
        CoTaskMemFree(Some(name.0.cast()));
        ensure!(path.is_dir(), "Choose a folder on the file system");
        Ok(Some(path))
    }
}

pub fn open_folder(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("Cannot create {}", path.display()))?;
    let status = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    ensure!(
        status.0 as isize > 32,
        "Explorer could not open {}",
        path.display()
    );
    Ok(())
}

pub fn copy_image(owner: HWND, frame: &Frame) -> Result<()> {
    let data = frame.dib();
    unsafe {
        // Allocate and fill before opening or clearing the user's clipboard.
        // Clear any extra bytes Windows allocates for alignment as well.
        let memory = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, data.len())?;
        let result = (|| -> Result<()> {
            let dest = GlobalLock(memory).cast::<u8>();
            ensure!(!dest.is_null(), "Could not lock clipboard memory");
            std::ptr::copy_nonoverlapping(data.as_ptr(), dest, data.len());
            let _ = GlobalUnlock(memory);
            for attempt in 0..8 {
                match OpenClipboard(Some(owner)) {
                    Ok(()) => break,
                    Err(err) if attempt == 7 => return Err(err).context("The clipboard is busy"),
                    Err(_) => std::thread::sleep(Duration::from_millis(12)),
                }
            }
            let transfer = EmptyClipboard()
                .and_then(|_| SetClipboardData(CF_DIB.0.into(), Some(HANDLE(memory.0))));
            let _ = CloseClipboard();
            transfer?;
            Ok(())
        })();
        // Windows assumes ownership only after SetClipboardData succeeds.
        if result.is_err() {
            let _ = GlobalFree(Some(memory));
        }
        result
    }
}

fn write_wide(buffer: &mut [u16], text: &str) {
    let capacity = buffer.len() - 1;
    for (out, ch) in buffer[..capacity].iter_mut().zip(text.encode_utf16()) {
        *out = ch;
    }
}

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
}

impl Tray {
    pub fn new(hwnd: HWND, icon: HICON) -> Self {
        Self { hwnd, icon }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            ..Default::default()
        }
    }

    pub fn install(&self) -> bool {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
        data.hIcon = self.icon;
        data.uCallbackMessage = TRAY_MESSAGE;
        write_wide(&mut data.szTip, APP_NAME);
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                return false;
            }
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool()
        }
    }

    pub fn notify(&self, title: &str, message: &str) {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
        write_wide(&mut data.szInfoTitle, title);
        write_wide(&mut data.szInfo, message);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
        }
    }
}

/// Keeps menu IDs local to a single native popup.
pub struct Menu<T: Copy> {
    handle: HMENU,
    items: Vec<T>,
}

impl<T: Copy> Menu<T> {
    pub fn new() -> Result<Self> {
        Ok(Self {
            handle: unsafe { CreatePopupMenu()? },
            items: Vec::new(),
        })
    }

    pub fn item(&mut self, label: &str, choice: T, checked: bool) -> Result<()> {
        let flags = if checked { MF_CHECKED } else { MF_STRING };
        unsafe {
            AppendMenuW(
                self.handle,
                flags,
                self.items.len() + 1,
                &HSTRING::from(label),
            )?;
        }
        self.items.push(choice);
        Ok(())
    }

    pub fn separator(&self) -> Result<()> {
        unsafe {
            AppendMenuW(self.handle, MF_SEPARATOR, 0, PCWSTR::null())?;
        }
        Ok(())
    }

    pub fn show(&self, owner: HWND, point: Point) -> Option<T> {
        unsafe {
            let _ = SetForegroundWindow(owner);
            let id = TrackPopupMenu(
                self.handle,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                None,
                owner,
                None,
            )
            .0;
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            self.items.get(id.checked_sub(1)? as usize).copied()
        }
    }
}

impl<T: Copy> Drop for Menu<T> {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.handle);
        }
    }
}

pub struct Hotkeys {
    owner: HWND,
    pub registered: [bool; 4],
}

impl Hotkeys {
    pub fn new(owner: HWND) -> Self {
        Self {
            owner,
            registered: [false; 4],
        }
    }

    pub fn set(&mut self, shortcuts: Shortcuts) {
        self.clear();
        let modifiers = match shortcuts {
            Shortcuts::CtrlShift => MOD_CONTROL | MOD_SHIFT,
            Shortcuts::CtrlAlt => MOD_CONTROL | MOD_ALT,
            Shortcuts::AltShift => MOD_ALT | MOD_SHIFT,
            Shortcuts::Off => return,
        };
        for mode in Mode::ALL {
            let key = b'0' as u32 + mode.number();
            self.registered[mode as usize] = unsafe {
                RegisterHotKey(
                    Some(self.owner),
                    mode.number() as i32,
                    modifiers | MOD_NOREPEAT,
                    key,
                )
                .is_ok()
            };
        }
    }

    fn clear(&mut self) {
        for mode in Mode::ALL {
            if std::mem::take(&mut self.registered[mode as usize]) {
                unsafe {
                    let _ = UnregisterHotKey(Some(self.owner), mode.number() as i32);
                }
            }
        }
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        self.clear();
    }
}
