//! Only the notification icon, an invisible message window and global shortcuts
//! live here. A second invocation of this executable owns one UI session. It
//! can exit with its entire graphics heap, including Windows' internal caches.
use crate::{
    native::{self, SHOW_PANEL},
    shell::{self, Hotkeys, TRAY_MESSAGE, Tray},
    storage::{Mode, Settings},
};
use anyhow::{Context, Result, ensure};
use std::{
    cell::RefCell,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::PathBuf,
    process::{Child, Command},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{
                CREATE_NO_WINDOW, CreateMutexW, INFINITE, ReleaseMutex, WaitForSingleObject,
            },
        },
        UI::{
            Shell::{NIN_BALLOONUSERCLICK, NIN_SELECT},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

// Keep the original single-instance rendezvous, including for older releases.
const CLASS: PCWSTR = w!("SimpleScreenshot.Main.9CCAC5A2");
const NAME: PCWSTR = w!("SimpleScreenshot");
pub const SESSION_ARG: &str = "--ui-session";
const ATTACH: u32 = WM_APP + 3;
const DETACH: u32 = WM_APP + 4;
pub const TRAY_CHANGED: u32 = WM_APP + 5;
const QUIT: isize = -1;

thread_local! {
    static HOST: RefCell<Option<Resident>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
struct Request(u32, WPARAM, LPARAM);

impl Request {
    const SHOW: Self = Self(SHOW_PANEL, WPARAM(0), LPARAM(0));

    fn post(self, panel: HWND) -> Result<()> {
        unsafe { PostMessageW(Some(panel), self.0, self.1, self.2)? }
        Ok(())
    }
}

struct Worker {
    child: Child,
    panel: Option<HWND>,
    pending: Option<Request>,
}

struct Resident {
    tray: Tray,
    tray_ready: bool,
    taskbar_created: u32,
    hotkeys: Hotkeys,
    settings_file: PathBuf,
    delay: u32,
    worker: Option<Worker>,
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

impl Resident {
    fn request(&mut self, request: Request) -> Result<()> {
        if let Some(worker) = &mut self.worker {
            if let Some(panel) = worker.panel {
                unsafe {
                    let _ = AllowSetForegroundWindow(worker.child.id());
                }
                if window_pid(panel) == worker.child.id() && request.post(panel).is_ok() {
                    return Ok(());
                }
            }
            // Coalesce duplicate tray clicks during launch or teardown.
            worker.pending.get_or_insert(request);
            return Ok(());
        }
        let child = Command::new(std::env::current_exe()?)
            .arg(SESSION_ARG)
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .context("Could not start the capture interface")?;
        unsafe {
            let _ = AllowSetForegroundWindow(child.id());
        }
        self.worker = Some(Worker {
            child,
            panel: None,
            pending: Some(request),
        });
        Ok(())
    }

    fn attach(&mut self, panel: HWND) -> Result<LRESULT> {
        let Some(worker) = &mut self.worker else {
            return Ok(LRESULT(0));
        };
        if worker.panel.is_some() || window_pid(panel) != worker.child.id() {
            return Ok(LRESULT(0));
        }
        let Some(request) = worker.pending.take() else {
            return Ok(LRESULT(0));
        };
        // The session owns registration during recording and editing. Do not
        // surrender our bindings until the right process has a real window.
        self.hotkeys.clear();
        worker.panel = Some(panel);
        request.post(panel)?;
        Ok(LRESULT(
            1 + 2 * self.delay as isize + self.tray_ready as isize,
        ))
    }

    fn detach(&mut self, panel: HWND, value: isize) -> LRESULT {
        if let Some(worker) = &mut self.worker
            && worker.panel == Some(panel)
            && window_pid(panel) == worker.child.id()
        {
            worker.panel = None;
            if value == QUIT {
                unsafe {
                    PostQuitMessage(0);
                }
            } else if matches!(value, 0 | 3 | 5 | 10) {
                self.delay = value as u32;
            }
            return LRESULT(1);
        }
        LRESULT(0)
    }

    fn exited(&mut self) -> Result<()> {
        let Some(mut worker) = self.worker.take() else {
            return Ok(());
        };
        let status = worker.child.wait()?;
        // Never rely on a child sending a final message. A crash must not
        // disable shortcuts, and freshly edited bindings must survive closure.
        let settings = Settings::load(&self.settings_file)?;
        self.hotkeys.set(settings.shortcuts);
        if let Some(request) = worker.pending.filter(|_| status.success()) {
            self.request(request)?;
        }
        Ok(())
    }

    fn handle(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Result<Option<LRESULT>> {
        match msg {
            ATTACH => return self.attach(HWND(wp.0 as _)).map(Some),
            DETACH => return Ok(Some(self.detach(HWND(wp.0 as _), lp.0))),
            SHOW_PANEL => self.request(Request::SHOW)?,
            WM_HOTKEY
                if (1..=Mode::ALL.len()).contains(&wp.0) && self.hotkeys.registered[wp.0 - 1] =>
            {
                self.request(Request(msg, wp, lp))?;
            }
            TRAY_MESSAGE => match lp.0 as u32 & 0xffff {
                NIN_SELECT | 0x401 | WM_LBUTTONUP => self.request(Request::SHOW)?,
                WM_CONTEXTMENU | NIN_BALLOONUSERCLICK => self.request(Request(msg, wp, lp))?,
                _ => {} // Hover and balloon lifecycle events must never spawn a UI.
            },
            WM_CLOSE => {
                if self.worker.is_none() {
                    unsafe {
                        PostQuitMessage(0);
                    }
                }
            }
            _ if msg != 0 && msg == self.taskbar_created => {
                self.tray_ready = self.tray.install();
                if let Some(panel) = self.worker.as_ref().and_then(|worker| worker.panel) {
                    Request(TRAY_CHANGED, WPARAM(self.tray_ready as usize), LPARAM(0))
                        .post(panel)?;
                } else if !self.tray_ready {
                    self.request(Request::SHOW)?;
                }
            }
            _ => return Ok(None),
        }
        Ok(Some(LRESULT(0)))
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let reply = HOST.with(|slot| {
        let mut state = slot.try_borrow_mut().ok()?;
        Some(state.as_mut()?.handle(msg, wp, lp))
    });
    match reply {
        Some(Ok(Some(reply))) => reply,
        Some(Err(error)) => {
            shell::error(None, &format!("{error:#}"));
            LRESULT(0)
        }
        _ if msg == WM_CLOSE => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

// The process handle and the normal message queue share one blocking wait.
// No resident timer, worker thread, periodic file reads or memory trimming.
fn pump() -> Result<()> {
    loop {
        let process = HOST.with(|slot| {
            let state = slot.borrow();
            state
                .as_ref()?
                .worker
                .as_ref()
                .map(|w| HANDLE(w.child.as_raw_handle()))
        });
        unsafe {
            let wake = MsgWaitForMultipleObjectsEx(
                Some(process.as_slice()),
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
            ensure!(wake != WAIT_FAILED, "The tray message loop failed");
            if process.is_some() && wake == WAIT_OBJECT_0 {
                HOST.with(|slot| slot.borrow_mut().as_mut().unwrap().exited())?;
                continue;
            }
            let mut msg = MSG::default();
            if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                DispatchMessageW(&msg);
            }
        }
    }
}

pub fn run() -> Result<()> {
    unsafe {
        // Own the mutex only during startup. Its open handle continues to
        // identify this instance once the tray window is ready for messages.
        let mutex = CreateMutexW(None, true, w!("Local\\SimpleScreenshot.9CCAC5A2"))?;
        let already_running = GetLastError() == ERROR_ALREADY_EXISTS;
        let _guard = OwnedHandle::from_raw_handle(mutex.0);
        if already_running {
            ensure!(
                matches!(
                    WaitForSingleObject(mutex, 5000),
                    WAIT_OBJECT_0 | WAIT_ABANDONED
                ),
                "Timed out waiting for SimpleScreenshot to start"
            );
            ReleaseMutex(mutex)?;
            let host = FindWindowW(CLASS, NAME).context("Could not find the running instance")?;
            let _ = AllowSetForegroundWindow(window_pid(host));
            return Request::SHOW.post(host);
        }
        let settings_file = Settings::file()?;
        let shortcuts = Settings::load(&settings_file)?.shortcuts;
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let icon = native::icon(instance, SM_CXSMICON)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        ensure!(
            RegisterClassExW(&class) != 0,
            "Could not register the tray window"
        );
        // A message-only window would miss the TaskbarCreated broadcast.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            NAME,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        let mut hotkeys = Hotkeys::new(hwnd);
        hotkeys.set(shortcuts);
        let tray = Tray::new(hwnd, icon);
        let tray_ready = tray.install();
        let mut host = Resident {
            tray,
            tray_ready,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            hotkeys,
            settings_file,
            delay: 0,
            worker: None,
        };
        if !tray_ready {
            host.request(Request::SHOW)?;
        }
        HOST.with(|slot| slot.replace(Some(host)));
        ReleaseMutex(mutex)?;
        let result = pump();
        HOST.with(|slot| slot.take());
        let _ = DestroyWindow(hwnd);
        result
    }
}

// Send only scalar values. The resident verifies the requesting window's
// process ID before handing over shortcuts or accepting a shutdown request.
fn signal(host: HWND, msg: u32, panel: HWND, value: isize) -> Result<usize> {
    let mut reply = 0;
    unsafe {
        SendMessageTimeoutW(
            host,
            msg,
            WPARAM(panel.0 as usize),
            LPARAM(value),
            SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
            5000,
            Some(&mut reply),
        );
    }
    ensure!(reply != 0, "Could not connect to the SimpleScreenshot tray");
    Ok(reply)
}

pub fn attach(panel: HWND) -> Result<(HWND, bool, u32)> {
    let host = unsafe { FindWindowW(CLASS, NAME)? };
    let options = signal(host, ATTACH, panel, 0)? - 1;
    Ok((host, options & 1 != 0, (options >> 1) as u32))
}

pub fn detach(host: HWND, panel: HWND, delay: u32, quit: bool) -> Result<()> {
    signal(
        host,
        DETACH,
        panel,
        if quit { QUIT } else { delay as isize },
    )?;
    // The host now queues new actions for the next session. Return any tray
    // click posted between the last empty queue check and that handoff.
    let mut msg = MSG::default();
    while !quit
        && unsafe { PeekMessageW(&mut msg, Some(panel), TRAY_MESSAGE, SHOW_PANEL, PM_REMOVE) }
            .as_bool()
        && msg.message != WM_QUIT
    {
        Request(msg.message, msg.wParam, msg.lParam).post(host)?;
    }
    Ok(())
}
