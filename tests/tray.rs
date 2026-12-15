//! Opt-in release check. Starts the real portable binary with the user's
//! existing shortcuts. Does not trigger a capture or change any settings.
use anyhow::{Context, Result, ensure};
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{ProcessStatus::*, Threading::*},
        UI::{Input::KeyboardAndMouse::VK_ESCAPE, Shell::NIN_SELECT, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

const HOST: PCWSTR = w!("SimpleScreenshot.Main.9CCAC5A2");
const PANEL: PCWSTR = w!("SimpleScreenshot.Session.9CCAC5A2");
const EXE: &str = env!("CARGO_BIN_EXE_simple-screenshot");

fn find(class: PCWSTR) -> Option<(HWND, u32)> {
    unsafe {
        let hwnd = FindWindowW(class, w!("SimpleScreenshot")).ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        Some((hwnd, pid))
    }
}

fn visible_panel() -> Option<(HWND, u32)> {
    find(PANEL).filter(|(hwnd, _)| unsafe { IsWindowVisible(*hwnd).as_bool() })
}

fn tray_event(host: HWND, event: u32) -> Result<()> {
    unsafe {
        PostMessageW(Some(host), WM_APP + 1, WPARAM(0), LPARAM(event as isize))?;
    }
    Ok(())
}

fn wait_for<T>(mut check: impl FnMut() -> Option<T>) -> Result<T> {
    let start = Instant::now();
    loop {
        if let Some(result) = check() {
            return Ok(result);
        }
        ensure!(
            start.elapsed() < Duration::from_secs(8),
            "Timed out waiting for the app"
        );
        sleep(Duration::from_millis(20));
    }
}

fn report(label: &str, process: &impl AsRawHandle) {
    let mut usage = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of_val(&usage) as u32;
    // PrivateWorkingSetSize is only available on recent Windows builds.
    if unsafe {
        GetProcessMemoryInfo(
            HANDLE(process.as_raw_handle()),
            (&raw mut usage).cast(),
            size,
        )
    }
    .is_ok()
    {
        println!(
            "{label}: private WS {:.2} MiB, private commit {:.2} MiB, total WS {:.2} MiB",
            usage.PrivateWorkingSetSize as f64 / 1048576.,
            usage.PrivateUsage as f64 / 1048576.,
            usage.WorkingSetSize as f64 / 1048576.
        );
    }
}

#[test]
#[ignore = "requires an interactive desktop with no other SimpleScreenshot instance running"]
fn tray_roundtrip() -> Result<()> {
    ensure!(
        find(HOST).is_none() && find(PANEL).is_none(),
        "Quit the existing instance before this test"
    );
    let mut app = Command::new(EXE).spawn()?;
    let result = (|| -> Result<()> {
        let (host, _) = wait_for(|| find(HOST).filter(|(_, pid)| *pid == app.id()))?;
        unsafe {
            WaitForInputIdle(HANDLE(app.as_raw_handle()), 5000);
        }
        sleep(Duration::from_millis(500));
        report("Tray startup", &app);
        ensure!(
            !unsafe { IsWindowVisible(host).as_bool() } && find(PANEL).is_none(),
            "Startup opened a panel instead of waiting in the tray"
        );
        tray_event(host, WM_MOUSEMOVE)?;
        sleep(Duration::from_millis(200));
        ensure!(find(PANEL).is_none(), "Tray hover started a UI session");
        for i in 0..4 {
            if i == 0 {
                ensure!(
                    Command::new(EXE).status()?.success(),
                    "Second launch failed"
                );
            } else {
                tray_event(host, NIN_SELECT)?;
            }
            if i == 3 {
                let (panel, _) = wait_for(visible_panel)?;
                unsafe { PostMessageW(Some(panel), WM_CLOSE, WPARAM(0), LPARAM(0))? }
                tray_event(host, NIN_SELECT)?;
                // Give the first session time to exit before looking for the new one.
                sleep(Duration::from_millis(300));
            }
            let (panel, pid) =
                wait_for(visible_panel).context("Tray click did not open a panel")?;
            ensure!(pid != app.id(), "The tray process owns the panel");
            let handle = unsafe {
                OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SYNCHRONIZE, false, pid)?
            };
            let ui = unsafe { OwnedHandle::from_raw_handle(handle.0) };
            sleep(Duration::from_millis(300));
            report("Open panel (worker only)", &ui);
            ensure!(Command::new(EXE).status()?.success());
            ensure!(
                find(PANEL) == Some((panel, pid)),
                "Second launch replaced the active session"
            );
            unsafe {
                match i {
                    0 => PostMessageW(Some(panel), WM_CLOSE, WPARAM(0), LPARAM(0))?,
                    1 => PostMessageW(
                        Some(panel),
                        WM_KEYDOWN,
                        WPARAM(VK_ESCAPE.0 as usize),
                        LPARAM(0),
                    )?,
                    2 => {
                        // Exit without a detach message. The next click must still work.
                        let thread = GetWindowThreadProcessId(panel, None);
                        PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0))?;
                    }
                    _ => {
                        SendMessageTimeoutW(
                            panel,
                            WM_CLOSE,
                            WPARAM(0),
                            LPARAM(0),
                            SMTO_ABORTIFHUNG,
                            3000,
                            None,
                        );
                    }
                }
                ensure!(
                    WaitForSingleObject(handle, 5000) == WAIT_OBJECT_0,
                    "UI process stayed alive"
                );
            }
            ensure!(
                app.try_wait()?.is_none() && find(PANEL).is_none(),
                "Did not return to tray"
            );
            sleep(Duration::from_millis(200));
            report("Tray after close", &app);
        }
        unsafe {
            PostMessageW(Some(host), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
        ensure!(
            wait_for(|| app.try_wait().ok().flatten())?.success(),
            "Tray failed to quit"
        );
        Ok(())
    })();
    if app.try_wait()?.is_none() {
        // Only the child we started, even if a different instance won the mutex.
        if let Some((hwnd, _)) = find(HOST).filter(|(_, pid)| *pid == app.id()) {
            unsafe {
                let thread = GetWindowThreadProcessId(hwnd, None);
                let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if unsafe { WaitForSingleObject(HANDLE(app.as_raw_handle()), 3000) } == WAIT_TIMEOUT {
            app.kill()?;
        }
        app.wait()?;
    }
    result
}
