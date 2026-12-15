//! Opt-in interactive test. Only the test panel is sampled. Saves use a
//! generated frame, a temporary folder, and an isolated settings file.
use super::*;
use crate::{
    desktop::WindowTarget,
    frame::Point,
    native::{APP, Windows},
    shell::TRAY_MESSAGE,
    storage::Shortcuts,
};
use std::{
    fs,
    time::{Duration, Instant},
};
use windows::Win32::{
    Graphics::Gdi::UpdateWindow,
    System::Com::*,
    UI::{HiDpi::*, Shell::NIN_SELECT},
};

fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> T {
    APP.with(|slot| f(slot.borrow_mut().as_mut().unwrap()))
}

fn send(hwnd: HWND, message: u32, w: usize, l: isize) {
    unsafe {
        SendMessageW(hwnd, message, Some(WPARAM(w)), Some(LPARAM(l)));
    }
}

fn draw(hwnd: HWND) {
    native::redraw(hwnd);
    unsafe {
        let _ = UpdateWindow(hwnd);
    }
}

fn drag(hwnd: HWND, from: (i32, i32), to: (i32, i32)) {
    let point = |(x, y): (i32, i32)| ((y << 16) | (x & 0xffff)) as isize;
    send(hwnd, WM_LBUTTONDOWN, 1, point(from));
    send(hwnd, WM_MOUSEMOVE, 1, point(to));
    draw(hwnd);
    send(hwnd, WM_LBUTTONUP, 0, point(to));
}

fn pump_until(done: impl Fn() -> bool) -> Result<()> {
    let start = Instant::now();
    while !done() {
        ensure!(
            start.elapsed() < Duration::from_secs(8),
            "No response from the app"
        );
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

#[test]
#[ignore = "opens short-lived windows and requires an interactive Windows desktop"]
fn desktop_roundtrip() -> Result<()> {
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let result = run();
    APP.with(|slot| slot.take());
    unsafe {
        CoUninitialize();
    }
    result
}

fn run() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("settings.json");
    let folder = dir.path().join("output");
    Settings {
        folder: Some(folder.clone()),
        shortcuts: Shortcuts::Off,
        ..Default::default()
    }
    .store(&file)?;
    let windows = Windows::create()?;
    let (panel, picker, editor) = (windows.panel, windows.picker, windows.editor);
    let mut app = App::new(windows, file.clone())?;
    let tray = app.tray_ready;
    app.hotkeys.set(Shortcuts::CtrlShift);
    let keys = app.hotkeys.registered;
    app.hotkeys.set(Shortcuts::Off);
    println!("Tray installed = {tray}, shortcut registrations = {keys:?}");
    APP.with(|slot| slot.replace(Some(app)));
    native::show(panel);
    draw(panel);
    let scale = with_app(|app| app.windows.scale(panel));
    let toggle = ((530. * scale) as i32, (346. * scale) as i32);
    drag(panel, toggle, toggle);
    ensure!(
        Settings::load(&file)?.clipboard,
        "Clipboard switch did not persist"
    );
    drag(panel, toggle, toggle);
    ensure!(
        !Settings::load(&file)?.clipboard,
        "Clipboard switch did not turn off"
    );
    println!("Panel, native input, preference persistence OK");

    if tray {
        send(panel, WM_CLOSE, 0, 0);
        ensure!(
            !unsafe { IsWindowVisible(panel) }.as_bool(),
            "Close to tray failed"
        );
        send(panel, TRAY_MESSAGE, 0, NIN_SELECT as isize);
        ensure!(
            unsafe { IsWindowVisible(panel) }.as_bool(),
            "Tray restore failed"
        );
        draw(panel);
    }

    // Only read a small flat patch inside the app's own Region button. No
    // desktop pixels are saved or printed.
    unsafe {
        SetWindowPos(
            panel,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )?;
        let _ = DwmFlush();
    }
    let pt = native::screen_pos(panel, (40., 90.), scale)?;
    let marker = |px: &[u8]| matches!(px[..3], [0x62, 0x6f, 9] | [0x4f, 0x59, 7]);
    let mut gdi = false;
    for delay in [0, 20, 80, 150, 300] {
        let started = Instant::now();
        pump_until(|| started.elapsed() >= Duration::from_millis(delay))?;
        if unsafe { WindowFromPoint(POINT { x: pt.x, y: pt.y }) } == panel {
            let shot = desktop::snapshot(Area::new(pt.x, pt.y, 3, 3))?;
            gdi = marker(shot.pixels());
            if gdi {
                break;
            }
        }
    }
    println!("GDI read of panel marker = {gdi}");
    unsafe {
        SetWindowPos(
            panel,
            Some(HWND_NOTOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )?;
    }

    // Verify full-window capture by targeting our own HWND. Pump UI messages
    // while the same worker used by the app acquires the frame.
    let target = WindowTarget {
        handle: panel.0 as isize,
        process: std::process::id(),
        bounds: native::client(panel)?,
        title: "Test panel".into(),
    };
    let capture = thread::spawn(move || window_capture::capture(&target));
    pump_until(|| capture.is_finished())?;
    let window = capture.join().unwrap().and_then(|frame| {
        let colored = frame
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| marker(px.as_slice()))
            .count();
        ensure!(
            colored > 500,
            "Window capture did not contain the panel marker"
        );
        Ok((frame.width(), frame.height()))
    });
    println!("Window capture = {window:?}");

    // Interrupt a hotkey capture during the countdown, before it takes pixels.
    with_app(|app| app.delay = 5);
    send(panel, WM_HOTKEY, 1, 0);
    ensure!(
        with_app(|app| matches!(app.stage, Stage::Waiting(Mode::Region))),
        "Region hotkey failed"
    );
    send(panel, WM_HOTKEY, ESCAPE_HOTKEY as usize, 0);
    ensure!(
        with_app(|app| matches!(app.stage, Stage::Idle)),
        "Pending capture did not cancel"
    );
    ensure!(!folder.exists(), "Cancel should not save");
    println!("Hotkey dispatch and timer cancellation OK");

    native::hide(panel);
    let sample = || Frame::from_bgra(640, 360, vec![234; 640 * 360 * 4]);
    let work = Area::from(desktop::monitor(desktop::cursor()?)?.rcWork);
    let bounds = Area::new(work.x + 20, work.y + 20, 640, 360);
    let selection = Picker::new(
        Mode::Region,
        bounds,
        sample()?,
        Vec::new(),
        Point::new(work.x + 50, work.y + 50),
    );
    with_app(|app| {
        app.restore_panel = true;
        app.stage = Stage::Picking(Box::new(selection));
        app.windows.show_picker(bounds)
    })?;
    draw(picker);
    drag(picker, (610, 346), (30, 14));
    draw(editor);
    ensure!(
        with_app(|app| matches!(app.stage, Stage::Editing(_))),
        "Region drag did not open the editor"
    );
    let r = native::client(editor)?;
    drag(
        editor,
        (r.w / 2 - 55, r.h / 2 - 40),
        (r.w / 2 + 55, r.h / 2 + 48),
    );
    draw(editor);
    let expected = with_app(|app| {
        let Stage::Editing(review) = &app.stage else {
            unreachable!()
        };
        assert!(review.editor.redacted());
        review.editor.image().rgb()
    });
    ensure!(!folder.exists(), "Editor wrote an unconfirmed image");
    send(editor, WM_KEYDOWN, VK_RETURN.0 as usize, 0);
    pump_until(|| with_app(|app| matches!(app.stage, Stage::Idle)))?;
    let png = fs::read_dir(&folder)?
        .next()
        .context("No output file")??
        .path();
    let mut reader =
        png::Decoder::new(std::io::BufReader::new(fs::File::open(png)?)).read_info()?;
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut bytes)?;
    ensure!(
        bytes == expected,
        "Saved file did not match the edited image"
    );
    println!("Region, safe blur, Enter and flattened PNG OK");

    with_app(|app| app.captured(Mode::Screen, sample()?))?;
    draw(editor);
    send(editor, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
    ensure!(fs::read_dir(&folder)?.count() == 1, "Escape saved a file");
    let updated = dir.path().join("Bilder – 📷");
    fs::create_dir(&updated)?;
    with_app(|app| {
        app.restore_panel = true;
        // A failed change must leave the previous working location intact.
        ensure!(app.set_folder(file.clone()).is_err());
        ensure!(app.settings.destination()? == folder);
        app.set_folder(updated.clone())?;
        app.command(crate::ui::Action::ToggleEdit)?;
        app.captured(Mode::All, sample()?)
    })?;
    pump_until(|| with_app(|app| matches!(app.stage, Stage::Idle)))?;
    let stats = Settings::load(&file)?.stats;
    assert_eq!((stats.saved, stats.protected, stats.copied), (2, 1, 0));
    assert_eq!(stats.by_mode, [1, 0, 0, 1]);
    ensure!(Settings::load(&file)?.destination()? == updated);
    ensure!(
        fs::read_dir(&folder)?.count() == 1 && fs::read_dir(&updated)?.count() == 1,
        "Quick save used the wrong folder"
    );
    draw(panel);
    let details = ((503. * scale) as i32, (476. * scale) as i32);
    drag(panel, details, details);
    draw(panel);
    ensure!(with_app(|app| app.details), "Statistics view did not open");
    send(panel, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
    ensure!(
        !with_app(|app| app.details),
        "Statistics view did not close"
    );
    println!("Cancel, folder change, quick save and local statistics OK");
    window?;
    ensure!(gdi, "GDI could not see the test window");
    ensure!(tray, "No Windows notification area");
    Ok(())
}
