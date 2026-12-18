use crate::{
    frame::{Frame, Point},
    shortcuts::{Shortcuts, key_name},
    storage::{APP_NAME, Mode},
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
mod overrides;
pub use overrides::RECORD_SHORTCUT;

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
    open(&HSTRING::from(path))
        .with_context(|| format!("Explorer could not open {}", path.display()))
}

pub fn open_repository() -> Result<()> {
    open(&HSTRING::from(crate::REPOSITORY)).context("Could not open the project in your browser")
}

fn open(target: &HSTRING) -> Result<()> {
    let status = unsafe { ShellExecuteW(None, w!("open"), target, None, None, SW_SHOWNORMAL) };
    ensure!(status.0 as isize > 32, "Windows could not open {target}");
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

    fn data(hwnd: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        }
    }

    pub fn install(&self) -> bool {
        let mut data = Self::data(self.hwnd);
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

    pub fn notify(owner: HWND, title: &str, message: &str) {
        let mut data = Self::data(owner);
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
            let _ = Shell_NotifyIconW(NIM_DELETE, &Self::data(self.hwnd));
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
        if !self.handle.is_invalid() {
            unsafe {
                let _ = DestroyMenu(self.handle);
            }
        }
    }
}

// Offer direct selection for keys that Windows might handle first (e.g.
// Print Screen) and for combinations people cannot easily press together.
pub fn choose_key(owner: HWND, point: Point) -> Result<Option<u16>> {
    let mut menu = Menu::new()?;
    menu.item("Print Screen", VK_SNAPSHOT.0, false)?;
    menu.separator()?;
    let mut group = |title: &str, keys: Vec<u16>| -> Result<()> {
        let mut child = Menu::<u16>::new()?;
        for key in keys {
            let label = key_name(key).replace('&', "&&");
            unsafe {
                AppendMenuW(
                    child.handle,
                    MF_STRING,
                    menu.items.len() + 1,
                    &HSTRING::from(label),
                )?;
            }
            menu.items.push(key);
        }
        unsafe {
            AppendMenuW(
                menu.handle,
                MF_POPUP,
                child.handle.0 as usize,
                &HSTRING::from(title),
            )?;
        }
        // DestroyMenu on the parent now owns the submenu.
        child.handle = HMENU::default();
        Ok(())
    };
    group("Letters", (VK_A.0..=VK_Z.0).collect())?;
    group("Digits", (VK_0.0..=VK_9.0).collect())?;
    group("Function keys", (VK_F1.0..=VK_F24.0).collect())?;
    group("Number pad", (VK_NUMPAD0.0..=VK_DIVIDE.0).collect())?;
    group(
        "Navigation",
        vec![
            VK_HOME.0, VK_END.0, VK_PRIOR.0, VK_NEXT.0, VK_LEFT.0, VK_RIGHT.0, VK_UP.0, VK_DOWN.0,
        ],
    )?;
    group(
        "Punctuation",
        (VK_OEM_1.0..=VK_OEM_3.0)
            .chain(VK_OEM_4.0..=VK_OEM_8.0)
            .chain([VK_OEM_102.0])
            .collect(),
    )?;
    group(
        "Other keys",
        vec![
            VK_SPACE.0,
            VK_TAB.0,
            VK_ESCAPE.0,
            VK_RETURN.0,
            VK_INSERT.0,
            VK_DELETE.0,
            VK_BACK.0,
            VK_PAUSE.0,
            VK_SCROLL.0,
            VK_CAPITAL.0,
            VK_NUMLOCK.0,
            VK_APPS.0,
        ],
    )?;
    Ok(menu.show(owner, point))
}

pub struct Hotkeys {
    owner: HWND,
    overrides: Option<overrides::Hook>,
    native: [bool; 4],
    pub registered: [bool; 4],
}

impl Hotkeys {
    pub fn new(owner: HWND) -> Self {
        Self {
            owner,
            overrides: None,
            native: [false; 4],
            registered: [false; 4],
        }
    }

    pub fn record(&mut self) {
        self.clear();
        self.overrides = overrides::Hook::install(self.owner, None).ok();
    }

    pub fn set(&mut self, shortcuts: Shortcuts) {
        self.clear();
        let bindings = Shortcuts(shortcuts.0.map(|s| s.filter(overrides::supported)));
        if bindings.0.iter().any(Option::is_some) {
            self.overrides = overrides::Hook::install(self.owner, Some(bindings)).ok();
        }
        for mode in Mode::ALL {
            let Some(shortcut) = shortcuts.get(mode) else {
                continue;
            };
            let i = mode as usize;
            if bindings.get(mode).is_some() && self.overrides.is_some() {
                self.registered[i] = true;
                continue;
            }
            self.native[i] = unsafe {
                RegisterHotKey(
                    Some(self.owner),
                    mode.number() as i32,
                    HOT_KEY_MODIFIERS(shortcut.modifiers) | MOD_NOREPEAT,
                    shortcut.key.into(),
                )
                .is_ok()
            };
            self.registered[i] = self.native[i];
        }
    }

    pub fn clear(&mut self) {
        self.overrides = None;
        self.registered = [false; 4];
        for mode in Mode::ALL {
            if std::mem::take(&mut self.native[mode as usize]) {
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
