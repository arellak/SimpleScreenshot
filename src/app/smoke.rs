//! Opt-in interactive test. Only the test panel is sampled. Saves use a
//! generated frame, a temporary folder, and an isolated settings file.
use super::*;
use crate::{
    desktop::WindowTarget,
    editor::Tool,
    native::{APP, Windows},
    shell::TRAY_MESSAGE,
    shortcuts::{Shortcut, Shortcuts},
    storage::Theme,
    ui::Action,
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
        shortcuts: Shortcuts([None; 4]),
        ..Default::default()
    }
    .store(&file)?;
    let windows = Windows::create()?;
    let (panel, picker, editor) = (windows.panel, windows.picker, windows.editor);
    let instance = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None)? };
    let icon = shell::Tray::new(panel, native::icon(instance.into(), SM_CXSMICON)?);
    let app = App::new(windows, file.clone(), |hwnd| Ok((hwnd, icon.install(), 0)))?;
    ensure!(
        app.painter.is_none(),
        "Created a renderer before the first paint"
    );
    let tray = app.tray_ready;
    APP.with(|slot| slot.replace(Some(app)));
    native::show(panel);
    draw(panel);
    ensure!(with_app(|app| app.finished().is_none()));
    ensure!(with_app(|app| app.painter.is_some()), "Panel did not paint");
    let scale = with_app(|app| app.windows.scale(panel));
    let click = |x: f32, y: f32| {
        let pt = ((x * scale).round() as i32, (y * scale).round() as i32);
        drag(panel, pt, pt);
        draw(panel);
    };
    click(68., 257.);
    click(665., 41.);
    ensure!(with_app(|app| app.page == Page::About));
    ensure!(with_app(
        |app| app.controls.hit((370., 211.)) == Some(Action::OpenRepository)
    ));
    click(369., 291.);
    ensure!(with_app(|app| app.page == Page::License(0)));
    click(668., 467.);
    ensure!(with_app(
        |app| app.page == Page::License(Page::LICENSE_STEP as usize)
    ));
    send(panel, WM_MOUSEWHEEL, 120 << 16, 0);
    ensure!(with_app(
        |app| app.page == Page::License(Page::LICENSE_STEP as usize - 3)
    ));
    send(panel, WM_KEYDOWN, VK_HOME.0 as usize, 0);
    ensure!(with_app(|app| app.page == Page::License(0)));
    send(panel, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
    ensure!(with_app(|app| app.page == Page::About));
    draw(panel);
    click(630., 41.);
    ensure!(with_app(|app| app.page == Page::Settings));
    println!("Settings, About, repository link target and offline license navigation OK");
    click(669., 230.);
    ensure!(
        Settings::load(&file)?.clipboard,
        "Clipboard switch did not persist"
    );
    click(669., 230.);
    ensure!(
        !Settings::load(&file)?.clipboard,
        "Clipboard switch did not turn off"
    );
    click(669., 298.);
    ensure!(Settings::load(&file)?.quick_region);
    click(669., 298.);
    ensure!(!Settings::load(&file)?.quick_region);
    click(669., 442.);
    ensure!(
        Settings::load(&file)?.theme == Theme::Light,
        "Light theme did not persist"
    );
    click(669., 442.);
    ensure!(
        Settings::load(&file)?.theme == Theme::Dark,
        "Dark theme did not persist"
    );
    println!("Panel, native input, themes and preference persistence OK");

    // Exercise both entry points. Avoid keys used by installed capture tools.
    click(65., 113.);
    click(660., 137.);
    ensure!(with_app(|app| app
        .recording
        .as_ref()
        .is_some_and(|r| r.mode == Mode::Region)));
    let ctrl_f23 = || {
        send(panel, WM_KEYDOWN, VK_CONTROL.0 as usize, 0);
        send(panel, WM_KEYDOWN, VK_F23.0 as usize, 0);
        send(panel, WM_KEYUP, VK_CONTROL.0 as usize, 0);
        draw(panel);
    };
    ctrl_f23();
    click(545., 388.);
    let binding = Some(Shortcut {
        modifiers: MOD_CONTROL.0,
        key: VK_F23.0,
    });
    ensure!(
        Settings::load(&file)?.shortcuts.get(Mode::Region) == binding,
        "Ctrl+F23 was not saved"
    );
    ensure!(with_app(|app| app.hotkeys.registered) == [true, false, false, false]);

    click(65., 165.);
    click(412., 228.);
    ctrl_f23();
    click(545., 388.);
    ensure!(with_app(|app| app
        .recording
        .as_ref()
        .is_some_and(|r| r.error.contains("Region"))));
    ensure!(Settings::load(&file)?.shortcuts.get(Mode::Window).is_none());
    send(panel, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
    draw(panel);
    ensure!(with_app(|app| app.hotkeys.registered[0]));

    // Occupy a different combination on another HWND to force a real
    // RegisterHotKey failure. Cancel must restore the working Ctrl+F23.
    unsafe {
        RegisterHotKey(Some(editor), 735, MOD_ALT | MOD_NOREPEAT, VK_F22.0.into())?;
    }
    click(410., 148.);
    send(panel, WM_SYSKEYDOWN, VK_MENU.0 as usize, 0);
    send(panel, WM_SYSKEYDOWN, VK_F22.0 as usize, 0);
    send(panel, WM_SYSKEYUP, VK_MENU.0 as usize, 0);
    draw(panel);
    click(545., 388.);
    ensure!(with_app(|app| app
        .recording
        .as_ref()
        .is_some_and(|r| r.error.contains("Windows"))));
    ensure!(Settings::load(&file)?.shortcuts.get(Mode::Region) == binding);
    click(443., 389.);
    unsafe {
        UnregisterHotKey(Some(editor), 735)?;
    }
    ensure!(with_app(|app| app.hotkeys.registered[0]));
    click(411., 228.);
    send(panel, WM_KEYUP, VK_SNAPSHOT.0 as usize, 0);
    ensure!(with_app(|app| app
        .recording
        .as_ref()
        .unwrap()
        .candidate
        .unwrap()
        .key
        == VK_SNAPSHOT.0));
    // Dismiss without ever asking Windows for the user's Print Screen key.
    send(panel, WM_KILLFOCUS, 0, 0);
    ensure!(with_app(
        |app| app.recording.is_none() && app.hotkeys.registered[0]
    ));
    draw(panel);
    click(71., 112.);
    println!(
        "Shortcut recording, native registration, conflict rollback and focus cancellation OK"
    );

    if tray {
        for (msg, key) in [(WM_CLOSE, 0), (WM_KEYDOWN, VK_ESCAPE.0 as usize)] {
            send(panel, msg, key, 0);
            ensure!(
                !unsafe { IsWindowVisible(panel) }.as_bool(),
                "Close to tray failed"
            );
            ensure!(with_app(|app| app.finished().is_some()));
            send(panel, WM_PAINT, 0, 0);
            ensure!(
                with_app(|app| app.painter.is_none()),
                "Hidden panel kept graphics resources"
            );
            send(panel, TRAY_MESSAGE, 0, NIN_SELECT as isize);
            ensure!(
                unsafe { IsWindowVisible(panel) }.as_bool(),
                "Tray restore failed"
            );
            draw(panel);
            ensure!(
                with_app(|app| app.painter.is_some()),
                "Panel did not repaint"
            );
        }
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
    let pt = native::screen_pos(panel, (205., 98.), scale)?;
    let marker = |px: &[u8]| matches!(px[..3], [0x68, 0xcf, 0xff] | [0x90, 0xde, 0xff]);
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
        with_app(|app| app.painter.is_none()),
        "Countdown retained the panel renderer"
    );
    ensure!(
        with_app(|app| matches!(app.stage, Stage::Waiting(Mode::Region))),
        "Region hotkey failed"
    );
    ensure!(with_app(|app| app.finished().is_none()));
    send(panel, WM_HOTKEY, ESCAPE_HOTKEY as usize, 0);
    ensure!(
        with_app(|app| matches!(app.stage, Stage::Idle)),
        "Pending capture did not cancel"
    );
    ensure!(!folder.exists(), "Cancel should not save");
    println!("Hotkey dispatch and timer cancellation OK");

    let sample = || Frame::from_bgra(640, 360, vec![234; 640 * 360 * 4]);
    let work = Area::from(desktop::monitor(desktop::cursor()?)?.rcWork);
    let bounds = Area::new(work.x + 20, work.y + 20, 640, 360);
    // Use the real hotkey, delay, overlay and export paths, substituting
    // only the frozen frame so real desktop content cannot reach the tests.
    let region = || -> Result<()> {
        send(panel, WM_HOTKEY, Mode::Region.number() as usize, 0);
        with_app(|app| {
            ensure!(matches!(app.stage, Stage::Waiting(Mode::Region)));
            ensure!(app.hotkeys.registered == [false; 4]);
            app.stop_waiting();
            app.present_capture(
                Mode::Region,
                bounds,
                sample()?,
                Point::new(work.x + 50, work.y + 50),
            )
        })?;
        draw(picker);
        Ok(())
    };
    region()?;
    let click_tool = |action| {
        let (x, y) = with_app(|app| app.controls.anchor(action)).expect("missing toolbar control");
        let pt = (x as i32 + 10, y as i32 - 10);
        drag(picker, pt, pt);
        draw(picker);
    };
    click_tool(Action::Tool(Tool::SafeBlur));
    drag(picker, (240, 172), (345, 218));
    draw(picker);
    // Enter after annotating without a region must not export the desktop.
    send(picker, WM_KEYDOWN, VK_RETURN.0 as usize, 0);
    draw(picker);
    ensure!(!folder.exists() && with_app(|app| matches!(app.stage, Stage::Picking(_))));
    drag(picker, (610, 346), (30, 115));
    draw(picker);
    ensure!(
        with_app(
            |app| matches!(&app.stage,Stage::Picking(s) if s.selection()==Some(Area::new(30,115,581,232)))
        ),
        "Region must remain in the selector after release"
    );
    ensure!(!unsafe { IsWindowVisible(editor) }.as_bool());
    // Hovering over a finished selection only needs repainting when the
    // magnifier is following the pointer. The shortcut leaves the crop intact.
    for (x, follows) in [(240, false), (241, true)] {
        send(picker, WM_KEYDOWN, VK_M.0 as usize, 0);
        draw(picker);
        ensure!(
            with_app(|app| match &mut app.stage {
                Stage::Picking(s) =>
                    s.move_to(Point::new(x, 189)) == follows
                        && s.selection() == Some(Area::new(30, 115, 581, 232)),
                _ => false,
            }),
            "Magnifier shortcut"
        );
    }
    send(picker, WM_KEYDOWN, VK_R.0 as usize, 0);
    drag(picker, (175, 153), (450, 310));
    draw(picker);
    click_tool(Action::Undo);
    click_tool(Action::Redo);
    click_tool(Action::Select);
    drag(picker, (610, 346), (580, 317));
    draw(picker);
    let expected = with_app(|app| {
        let Stage::Picking(selection) = &app.stage else {
            unreachable!()
        };
        assert_eq!(selection.selection(), Some(Area::new(30, 115, 551, 203)));
        let crop = selection.export().unwrap().unwrap();
        assert!(crop.redacted());
        crop.image().rgb()
    });
    ensure!(!folder.exists(), "Selector wrote an unconfirmed image");
    send(picker, WM_KEYDOWN, VK_RETURN.0 as usize, 0);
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
    ensure!(with_app(|app| app.hotkeys.registered[0]));
    region()?;
    // Switch speed in the middle of a real capture gesture on the sample.
    // The Shift move covers 40 by 20 input pixels, then one normal pixel.
    let point = |x: i32, y: i32| ((y << 16) | x) as isize;
    let original = desktop::cursor()?;
    send(picker, WM_LBUTTONDOWN, 1, point(40, 130));
    send(picker, WM_MOUSEMOVE, 1, point(220, 180));
    send(picker, WM_KEYDOWN, VK_SHIFT.0 as usize, 0);
    send(picker, WM_MOUSEMOVE, 1 | native::MK_SHIFT, point(260, 200));
    let slow = native::mouse(picker);
    let crop = with_app(|app| match &app.stage {
        Stage::Picking(s) => s.selection(),
        _ => None,
    });
    send(picker, WM_KEYUP, VK_SHIFT.0 as usize, 0);
    send(picker, WM_MOUSEMOVE, 1, point(231, 186));
    send(picker, WM_LBUTTONUP, 0, point(231, 186));
    unsafe { SetCursorPos(original.x, original.y)? };
    ensure!(
        crop == Some(Area::new(40, 130, 191, 56)),
        "Shift crop was {crop:?}"
    );
    ensure!(
        slow? == Point::new(230, 185),
        "System pointer and lens diverged"
    );
    ensure!(
        with_app(|app| matches!(&app.stage, Stage::Picking(s)
        if s.selection() == Some(Area::new(40, 130, 192, 57)))),
        "Shift release moved the crop"
    );
    println!("Shift precision, native cursor alignment and normal speed after release OK");
    draw(picker);
    send(picker, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
    ensure!(with_app(|app| matches!(app.stage, Stage::Idle)));
    ensure!(fs::read_dir(&folder)?.count() == 1, "Escape saved a region");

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
    click(68., 257.);
    click(669., 298.);
    region()?;
    send(picker, WM_KEYDOWN, VK_B.0 as usize, 0);
    drag(picker, (72, 155), (445, 245));
    draw(picker);
    ensure!(with_app(|app| matches!(app.stage, Stage::Picking(_))));
    send(picker, WM_KEYDOWN, VK_V.0 as usize, 0);
    drag(picker, (56, 130), (468, 277));
    pump_until(|| with_app(|app| matches!(app.stage, Stage::Idle)))?;
    let stats = Settings::load(&file)?.stats;
    ensure!((stats.saved, stats.protected) == (3, 2) && fs::read_dir(&updated)?.count() == 2);
    println!("Region cancellation and optional save on release with preselection redaction OK");
    draw(panel);
    click(68., 210.);
    draw(panel);
    ensure!(
        with_app(|app| app.page == Page::Stats),
        "Statistics view did not open"
    );
    send(panel, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
    ensure!(
        !with_app(|app| app.page == Page::Stats),
        "Statistics view did not close"
    );
    draw(panel);
    click(65., 165.);
    click(410., 148.);
    click(168., 389.);
    ensure!(Settings::load(&file)?.shortcuts == Shortcuts([None; 4]));
    ensure!(!with_app(|app| app.hotkeys.registered[0]));
    println!("Cancel, folder change, quick save, shortcut clearing and local statistics OK");
    window?;
    ensure!(gdi, "GDI could not see the test window");
    ensure!(tray, "No Windows notification area");
    Ok(())
}
