use super::*;
use crate::{editor::Editor, frame::Point};
use std::process::Command;
use windows::Win32::{
    Foundation::HGLOBAL,
    System::{StationsAndDesktops::*, Threading::GetCurrentThreadId},
};

/// A window station has its own clipboard. Use a fresh noninteractive one
/// in a child test process, with no fallback to the user's window station.
#[test]
#[ignore = "requires permission to create a private Windows window station"]
fn isolated_clipboard() -> Result<()> {
    const CHILD: &str = "SIMPLE_SCREENSHOT_PRIVATE_CLIPBOARD_TEST";
    if std::env::var_os(CHILD).is_none() {
        let status = Command::new(std::env::current_exe()?)
            .env(CHILD, "1")
            .args([
                "--exact",
                "shell::clipboard_test::isolated_clipboard",
                "--ignored",
                "--nocapture",
            ])
            .status()?;
        ensure!(status.success(), "Private clipboard test failed");
        return Ok(());
    }

    unsafe {
        let previous = GetProcessWindowStation()?;
        let original_desktop = GetThreadDesktop(GetCurrentThreadId())?;
        let access = WINSTA_ACCESSCLIPBOARD
            | WINSTA_CREATEDESKTOP
            | WINSTA_READATTRIBUTES
            | WINSTA_ACCESSGLOBALATOMS;
        let station = CreateWindowStationW(None, CWF_CREATE_ONLY, access as u32, None)?;
        ensure!(station != previous);
        SetProcessWindowStation(station)?;
        let desktop = CreateDesktopW(
            w!("ClipboardTest"),
            None,
            None,
            DESKTOP_CONTROL_FLAGS(0),
            DESKTOP_CREATEWINDOW.0 | DESKTOP_READOBJECTS.0 | DESKTOP_WRITEOBJECTS.0,
            None,
        )?;
        SetThreadDesktop(desktop)?;

        let current = GetProcessWindowStation()?;
        let mut flags = USEROBJECTFLAGS::default();
        GetUserObjectInformationW(
            HANDLE(current.0),
            UOI_FLAGS,
            Some((&raw mut flags).cast()),
            size_of_val(&flags) as u32,
            None,
        )?;
        ensure!(current == station && flags.dwFlags & WSF_VISIBLE as u32 == 0);
        ensure!(GetThreadDesktop(GetCurrentThreadId())? == desktop);
        ensure!(
            CountClipboardFormats() == 0,
            "Expected a new empty private clipboard"
        );
        let owner = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            1,
            1,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )?;

        let mut e = Editor::new(Frame::from_bgra(
            16,
            8,
            (0..512).map(|i| i as u8).collect(),
        )?);
        e.begin(Point::new(1, 2), 2);
        e.extend(Point::new(9, 4));
        e.commit();
        let cropped = e.cropped(crate::frame::Area::new(1, 1, 13, 6))?;
        ensure!(cropped.redacted());
        copy_image(owner, cropped.image())?;
        OpenClipboard(Some(owner))?;
        let handle = GetClipboardData(CF_DIB.0.into())?;
        let memory = HGLOBAL(handle.0);
        let expected = e.image().crop(crate::frame::Area::new(1, 1, 13, 6))?.dib();
        let size = GlobalSize(memory);
        ensure!(size >= expected.len());
        let data = GlobalLock(memory).cast::<u8>();
        ensure!(!data.is_null());
        let (image, padding) = std::slice::from_raw_parts(data, size).split_at(expected.len());
        let same = image == expected && padding.iter().all(|&b| b == 0);
        let _ = GlobalUnlock(memory);
        CloseClipboard()?;
        DestroyWindow(owner)?;
        SetProcessWindowStation(previous)?;
        SetThreadDesktop(original_desktop)?;
        CloseDesktop(desktop)?;
        CloseWindowStation(station)?;
        ensure!(same, "The CF_DIB pixels did not match the flattened image");
    }
    Ok(())
}
