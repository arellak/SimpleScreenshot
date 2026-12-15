mod commands;
mod input;
#[cfg(test)]
mod smoke;

use crate::{
    desktop,
    editor::Editor,
    frame::{Area, Frame, Point},
    native::{self, Windows},
    paint::Painter,
    shell::{self, Hotkeys},
    shortcuts::Recording,
    storage::{self, Mode, Saved, Settings},
    ui::{Controls, Page, Panel, Picker, Review},
    window_capture,
};
use anyhow::{Context, Result, anyhow, ensure};
use std::{
    path::PathBuf,
    thread::{self, JoinHandle},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::DwmFlush,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};

const START_TIMER: usize = 1;
const WORK_TIMER: usize = 2;
const ESCAPE_HOTKEY: i32 = 9;

enum Stage {
    Idle,
    Waiting(Mode),
    Picking(Box<Picker>),
    Window(JoinHandle<Result<Frame>>),
    Editing(Box<Review>),
    Saving(JoinHandle<WriteResult>),
}

enum Document {
    Quick(Frame),
    Edited(Editor),
}

impl Document {
    fn image(&self) -> &Frame {
        match self {
            Self::Quick(frame) => frame,
            Self::Edited(editor) => editor.image(),
        }
    }

    fn review(self, mode: Mode) -> Review {
        match self {
            Self::Quick(frame) => Review::new(mode, frame),
            Self::Edited(editor) => Review::from_editor(mode, editor),
        }
    }
}

struct WriteResult {
    mode: Mode,
    document: Document,
    copy: bool,
    result: Result<Saved>,
}

pub struct App {
    // The resident owns the icon throughout a UI session.
    tray_owner: HWND,
    quit: bool,
    hotkeys: Hotkeys,
    pub windows: Windows,
    stage: Stage,
    painter: Option<Painter>,
    controls: Controls,
    settings: Settings,
    settings_file: PathBuf,
    folder_label: String,
    status: String,
    delay: u32,
    restore_panel: bool,
    tray_ready: bool,
    page: Page,
    recording: Option<Recording>,
}

impl App {
    pub fn new(
        windows: Windows,
        settings_file: PathBuf,
        attach: impl FnOnce(HWND) -> Result<(HWND, bool, u32)>,
    ) -> Result<Self> {
        let settings = Settings::load(&settings_file)?;
        windows.set_theme(settings.theme);
        let folder_label = Self::folder_label(&settings);
        let mut hotkeys = Hotkeys::new(windows.panel);
        // Keep the resident's shortcuts live during disk and shell lookups.
        // Attachment transfers them and queues the first request.
        let (tray_owner, tray_ready, delay) = attach(windows.panel)?;
        hotkeys.set(settings.shortcuts);
        let status = if tray_ready {
            String::new()
        } else {
            "Tray unavailable. Closing the window quits the app.".into()
        };
        Ok(Self {
            tray_owner,
            quit: false,
            hotkeys,
            windows,
            settings,
            settings_file,
            folder_label,
            tray_ready,
            status,
            painter: None,
            controls: Controls::default(),
            stage: Stage::Idle,
            delay,
            restore_panel: false,
            page: Page::Capture,
            recording: None,
        })
    }

    pub fn finished(&self) -> Option<(HWND, u32, bool)> {
        let idle = matches!(self.stage, Stage::Idle)
            && !unsafe { IsWindowVisible(self.windows.panel).as_bool() };
        (self.quit || idle).then_some((self.tray_owner, self.delay, self.quit))
    }

    fn folder_label(settings: &Settings) -> String {
        settings
            .destination()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "Choose a save folder".to_owned())
    }

    fn draw(&mut self, hwnd: HWND) -> Result<()> {
        native::paint(hwnd, |dc, area| {
            // Validate stale paint messages without recreating a hidden surface.
            if !unsafe { IsWindowVisible(hwnd).as_bool() } {
                return Ok(());
            }
            let scale = self.windows.scale(hwnd);
            if self.painter.is_none() {
                self.painter = Some(Painter::new()?);
            }
            self.painter
                .as_ref()
                .unwrap()
                .paint(dc, area, scale, |p, bounds| {
                    if hwnd == self.windows.panel {
                        Panel {
                            page: self.page,
                            recording: self.recording.as_ref(),
                            settings: &self.settings,
                            folder: &self.folder_label,
                            delay: self.delay,
                            registered: self.hotkeys.registered,
                            status: &self.status,
                        }
                        .draw(p, &mut self.controls);
                    } else if hwnd == self.windows.editor
                        && let Stage::Editing(review) = &mut self.stage
                    {
                        review.draw(
                            p,
                            &mut self.controls,
                            bounds,
                            scale,
                            self.settings.clipboard,
                            self.settings.theme,
                        )?;
                    } else if hwnd == self.windows.picker
                        && let Stage::Picking(picker) = &mut self.stage
                    {
                        picker.draw(
                            p,
                            &mut self.controls,
                            bounds,
                            self.settings.theme,
                            self.settings.clipboard,
                        )?;
                    }
                    Ok(())
                })
        })
    }

    pub fn report_error(&mut self, hwnd: HWND, message: u32, error: &anyhow::Error) {
        if message == WM_PAINT {
            // Avoid an endless paint/error cycle if the display was detached.
            native::hide(hwnd);
            if hwnd == self.windows.panel {
                unsafe {
                    PostQuitMessage(1);
                }
            } else {
                self.finish();
            }
        } else if matches!(self.stage, Stage::Idle | Stage::Waiting(_)) {
            self.finish();
        }
        let owner = unsafe { IsWindowVisible(hwnd).as_bool() }.then_some(hwnd);
        shell::error(owner, &format!("{error:#}"));
        if let Some(window) = owner {
            native::redraw(window);
        }
    }

    fn start_timer(&self, id: usize, millis: u32) -> Result<()> {
        let timer = unsafe { SetTimer(Some(self.windows.panel), id, millis, None) };
        ensure!(timer != 0, "Could not start the capture timer");
        Ok(())
    }

    fn stop_timer(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.windows.panel), id);
        }
    }

    fn hide_panel(&mut self) {
        native::hide(self.windows.panel);
        self.page = Page::Capture;
        self.controls = Controls::default();
        self.painter = None;
    }

    fn request_capture(&mut self, mode: Mode) -> Result<()> {
        if !matches!(self.stage, Stage::Idle) || self.recording.is_some() {
            return Ok(());
        }
        let panel = self.windows.panel;
        self.restore_panel =
            unsafe { IsWindowVisible(panel).as_bool() && !IsIconic(panel).as_bool() };
        self.status.clear();
        // A user may bind plain B, Enter, Ctrl+C, etc. Release the global
        // bindings so local editing commands still work during the capture.
        self.hotkeys.clear();
        self.hide_panel();
        self.stage = Stage::Waiting(mode);
        if self.delay > 0 {
            unsafe {
                let _ =
                    RegisterHotKey(Some(panel), ESCAPE_HOTKEY, MOD_NOREPEAT, VK_ESCAPE.0.into());
            }
        }
        // Let Explorer dismiss the tray menu and DWM retire our panel first.
        self.start_timer(START_TIMER, (self.delay * 1000).max(100))
    }

    fn stop_waiting(&self) {
        self.stop_timer(START_TIMER);
        if self.delay > 0 {
            unsafe {
                let _ = UnregisterHotKey(Some(self.windows.panel), ESCAPE_HOTKEY);
            }
        }
    }

    fn take_picture(&mut self, mode: Mode) -> Result<()> {
        self.stop_waiting();
        self.stage = Stage::Idle;
        unsafe {
            let _ = DwmFlush();
        }
        let cursor = desktop::cursor()?;
        let bounds = if mode == Mode::Screen {
            Area::from(desktop::monitor(cursor)?.rcMonitor)
        } else {
            desktop::virtual_screen()
        };
        let frame = desktop::snapshot(bounds)?;
        self.present_capture(mode, bounds, frame, cursor)
    }

    fn present_capture(
        &mut self,
        mode: Mode,
        bounds: Area,
        frame: Frame,
        cursor: Point,
    ) -> Result<()> {
        if matches!(mode, Mode::Window | Mode::Region) {
            let targets = if mode == Mode::Window {
                desktop::windows()?
            } else {
                Vec::new()
            };
            let picker = Picker::new(
                mode,
                bounds,
                frame,
                targets,
                cursor,
                self.settings.quick_region,
            );
            self.windows.show_picker(bounds)?;
            self.stage = Stage::Picking(Box::new(picker));
            native::redraw(self.windows.picker);
        } else {
            self.captured(mode, frame)?;
        }
        Ok(())
    }

    fn choose_window(&mut self) -> Result<()> {
        let Stage::Picking(picker) = &self.stage else {
            return Ok(());
        };
        let Some(target) = picker.target().cloned() else {
            return Ok(());
        };
        self.start_timer(WORK_TIMER, 32)?;
        native::hide(self.windows.picker);
        self.stage = Stage::Window(thread::spawn(move || window_capture::capture(&target)));
        self.painter = None;
        Ok(())
    }

    fn captured(&mut self, mode: Mode, frame: Frame) -> Result<()> {
        if self.settings.edit {
            self.edit(Review::new(mode, frame))
        } else {
            self.save(mode, Document::Quick(frame), self.settings.clipboard)
        }
    }

    fn edit(&mut self, review: Review) -> Result<()> {
        let label = review.mode.label();
        self.controls = Controls::default();
        self.windows.show_editor(label)?;
        self.stage = Stage::Editing(Box::new(review));
        native::redraw(self.windows.editor);
        Ok(())
    }

    fn confirm(&mut self, force_copy: bool) -> Result<()> {
        if let Stage::Picking(picker) = &self.stage {
            if picker.dragging() {
                return Ok(());
            }
            if picker.mode == Mode::Window {
                return self.choose_window();
            }
            let Some(region) = picker.export()? else {
                // If the user drew first, Enter takes them to the selection tool.
                if let Stage::Picking(picker) = &mut self.stage {
                    picker.action(crate::ui::Action::Select);
                }
                native::redraw(self.windows.picker);
                return Ok(());
            };
            native::release_mouse();
            native::hide(self.windows.picker);
            self.stage = Stage::Idle;
            return self.save(
                Mode::Region,
                Document::Edited(region),
                force_copy || self.settings.clipboard,
            );
        }
        if !matches!(self.stage, Stage::Editing(_)) {
            return Ok(());
        }
        native::release_mouse();
        let Stage::Editing(mut review) = std::mem::replace(&mut self.stage, Stage::Idle) else {
            unreachable!()
        };
        review.end();
        native::hide(self.windows.editor);
        self.save(
            review.mode,
            Document::Edited(review.editor),
            force_copy || self.settings.clipboard,
        )
    }

    fn save(&mut self, mode: Mode, document: Document, copy: bool) -> Result<()> {
        // The worker needs only the document, not the full preview surface.
        self.painter = None;
        let folder = self.settings.destination();
        if let Err(err) = self.start_timer(WORK_TIMER, 32) {
            self.edit(document.review(mode))?;
            return Err(err);
        }
        self.stage = Stage::Saving(thread::spawn(move || {
            let result = folder.and_then(|folder| storage::save_png(document.image(), &folder));
            WriteResult {
                mode,
                document,
                copy,
                result,
            }
        }));
        Ok(())
    }

    fn tick(&mut self, id: usize) -> Result<()> {
        match (&self.stage, id) {
            (Stage::Waiting(mode), START_TIMER) => return self.take_picture(*mode),
            (Stage::Window(task), WORK_TIMER) if task.is_finished() => {}
            (Stage::Saving(task), WORK_TIMER) if task.is_finished() => {}
            _ => return Ok(()),
        }
        self.stop_timer(WORK_TIMER);
        match std::mem::replace(&mut self.stage, Stage::Idle) {
            Stage::Window(task) => {
                let frame = task
                    .join()
                    .map_err(|_| anyhow!("The capture worker stopped"))??;
                self.captured(Mode::Window, frame)
            }
            Stage::Saving(task) => {
                let result = task.join().map_err(|_| anyhow!("The PNG writer stopped"))?;
                self.saved(result)
            }
            _ => unreachable!(),
        }
    }

    fn saved(&mut self, job: WriteResult) -> Result<()> {
        let saved = match job.result {
            Ok(saved) => saved,
            Err(error) => {
                // Keep the finished pixels available for a retry, including
                // quick captures and the flattened crop from the selector.
                self.edit(job.document.review(job.mode))?;
                let text = format!(
                    "{error:#}\n\nYour screenshot is still open. Choose a different folder and try saving again?"
                );
                let yes = unsafe {
                    MessageBoxW(
                        Some(self.windows.editor),
                        &HSTRING::from(text),
                        w!("Screenshot not saved"),
                        MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND,
                    ) == IDYES
                };
                if yes && self.change_folder(self.windows.editor)? {
                    self.confirm(job.copy)?;
                } else {
                    native::redraw(self.windows.editor);
                }
                return Ok(());
            }
        };
        let copy = job
            .copy
            .then(|| shell::copy_image(self.windows.panel, job.document.image()))
            .transpose();
        let copied = matches!(copy, Ok(Some(())));
        let protected = matches!(&job.document, Document::Edited(editor) if editor.redacted());
        self.settings
            .stats
            .record(job.mode, &saved, copied, protected);
        let stats = self.settings.store(&self.settings_file);
        let filename = saved.path.file_name().unwrap_or_default().to_string_lossy();
        let title = if copied {
            "Saved and copied"
        } else {
            "Screenshot saved"
        };
        self.status = format!("{title}  ·  {filename}");
        if !self.restore_panel {
            shell::Tray::notify(self.tray_owner, title, &filename);
        }
        self.finish();
        copy.with_context(|| {
            format!(
                "Saved {} but could not copy the image",
                saved.path.display()
            )
        })?;
        stats.context("The screenshot was saved but the statistics could not be updated")?;
        Ok(())
    }

    fn finish(&mut self) {
        if matches!(self.stage, Stage::Waiting(_)) {
            self.stop_waiting();
        }
        native::release_mouse();
        native::hide(self.windows.editor);
        native::hide(self.windows.picker);
        self.controls = Controls::default();
        self.stage = Stage::Idle;
        if self.recording.is_none() {
            self.hotkeys.set(self.settings.shortcuts);
        }
        // Release the potentially multi-monitor Direct2D backing surface
        // when we're done. No captured pixels are needed in the tray.
        self.painter = None;
        if std::mem::take(&mut self.restore_panel) || !self.tray_ready {
            native::show(self.windows.panel);
        }
    }

    fn cancel(&mut self) {
        if matches!(
            self.stage,
            Stage::Editing(_) | Stage::Picking(_) | Stage::Waiting(_)
        ) {
            self.finish();
        }
    }
}
