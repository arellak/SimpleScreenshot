use super::{App, Stage};
use crate::{
    desktop,
    frame::Point,
    native,
    shell::{self, Menu},
    shortcuts::{Recording, Shortcut, Shortcuts},
    storage::{Mode, Settings, Theme},
    ui::{Action, Page, delay_label},
};
use anyhow::{Context, Result};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

impl App {
    fn preferences(&mut self, update: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut next = self.settings.clone();
        update(&mut next);
        next.store(&self.settings_file)
            .context("Could not save your preferences")?;
        self.settings = next;
        self.folder_label = Self::folder_label(&self.settings);
        self.status.clear();
        native::redraw(self.windows.panel);
        Ok(())
    }

    pub(super) fn change_folder(&mut self, owner: HWND) -> Result<bool> {
        let current = self.settings.destination().ok();
        let Some(folder) = shell::choose_folder(owner, current.as_deref())? else {
            return Ok(false);
        };
        self.set_folder(folder)?;
        Ok(true)
    }

    pub(super) fn set_folder(&mut self, folder: std::path::PathBuf) -> Result<()> {
        // Check writability now instead of losing the next quick capture.
        tempfile::NamedTempFile::new_in(&folder)
            .with_context(|| format!("Cannot write to {}", folder.display()))?;
        self.preferences(|s| s.folder = Some(folder))
    }

    fn menu_position(&self, action: Action) -> Result<Point> {
        let panel = self.windows.panel;
        if let Some(pos) = self.controls.anchor(action) {
            native::screen_pos(panel, pos, self.windows.scale(panel))
        } else {
            desktop::cursor()
        }
    }

    fn choose_delay(&mut self) -> Result<()> {
        let mut menu = Menu::new()?;
        for secs in [0, 3, 5, 10] {
            menu.item(&delay_label(secs), secs, secs == self.delay)?;
        }
        if let Some(delay) = menu.show(self.windows.panel, self.menu_position(Action::Delay)?) {
            self.delay = delay;
            self.status = if delay > 0 {
                "Press Esc during the delay to cancel a capture.".into()
            } else {
                String::new()
            };
        }
        Ok(())
    }

    pub(super) fn cancel_recording(&mut self) {
        if self.recording.take().is_some() {
            self.hotkeys.set(self.settings.shortcuts);
            self.controls = Default::default();
            native::redraw(self.windows.panel);
        }
    }

    fn apply_shortcut(&mut self, value: Option<Shortcut>) -> Result<()> {
        let Some(recording) = &mut self.recording else {
            return Ok(());
        };
        let mode = recording.mode;
        let mut next = self.settings.shortcuts;
        if let Some(key) = value
            && let Some(other) = next.conflict(mode, key)
        {
            recording.error = format!("Already assigned to {}. Choose another key.", other.label());
            return Ok(());
        }
        next.0[mode as usize] = value;
        self.hotkeys.set(next);
        if value.is_some() && !self.hotkeys.registered[mode as usize] {
            self.hotkeys.clear();
            recording.error = "Windows or another app has reserved this shortcut.".into();
            return Ok(());
        }
        self.recording = None;
        self.controls = Default::default();
        if let Err(error) = self.preferences(|s| s.shortcuts = next) {
            self.hotkeys.set(self.settings.shortcuts);
            return Err(error);
        }
        Ok(())
    }

    fn recording_action(&mut self, action: Action) -> Result<()> {
        if action == Action::PickKey {
            let at = self.menu_position(action)?;
            if let Some(key) = shell::choose_key(self.windows.panel, at)?
                && let Some(r) = &mut self.recording
            {
                let modifiers = r.preview_modifiers();
                r.record(key, modifiers);
            }
        } else if let Some(r) = &mut self.recording {
            match action {
                Action::ToggleModifier(mask) => r.toggle(mask),
                Action::DefaultShortcut => {
                    *r = Recording::new(r.mode);
                    r.candidate = Shortcuts::default().get(r.mode);
                }
                Action::ClearShortcut => self.apply_shortcut(None)?,
                Action::ApplyShortcut => {
                    if let Some(key) = r.candidate {
                        self.apply_shortcut(Some(key))?;
                    }
                }
                Action::Cancel => self.cancel_recording(),
                _ => {}
            }
        }
        native::redraw(self.windows.panel);
        Ok(())
    }

    pub(super) fn show(&self) {
        match self.stage {
            Stage::Idle => native::show(self.windows.panel),
            Stage::Picking(_) => native::show(self.windows.picker),
            Stage::Editing(_) => native::show(self.windows.editor),
            _ => {}
        }
    }

    pub(super) fn tray_menu(&mut self, pos: Point) -> Result<()> {
        self.cancel_recording();
        let mut menu = Menu::new()?;
        if matches!(self.stage, Stage::Waiting(_)) {
            menu.item("Cancel pending capture", Action::Cancel, false)?;
        } else if matches!(self.stage, Stage::Idle) {
            for mode in Mode::ALL {
                let mut label = mode.label().to_string();
                if self.hotkeys.registered[mode as usize] {
                    label.push('\t');
                    if let Some(key) = self.settings.shortcuts.get(mode) {
                        label.push_str(&key.label().replace('&', "&&"));
                    }
                }
                menu.item(&label, Action::Capture(mode), false)?;
            }
            menu.separator()?;
            menu.item(
                "Save region on release",
                Action::ToggleQuickRegion,
                self.settings.quick_region,
            )?;
            menu.item(
                "Review window and screen captures",
                Action::ToggleEdit,
                self.settings.edit,
            )?;
            menu.item(
                "Copy to clipboard",
                Action::ToggleClipboard,
                self.settings.clipboard,
            )?;
            menu.separator()?;
            menu.item("Open save folder", Action::OpenFolder, false)?;
            menu.item("Global shortcuts", Action::Page(Page::Shortcuts), false)?;
            menu.item("Settings", Action::Page(Page::Settings), false)?;
            menu.item("Statistics", Action::Page(Page::Stats), false)?;
            menu.separator()?;
            menu.item("Quit SimpleScreenshot", Action::Quit, false)?;
        } else if matches!(self.stage, Stage::Editing(_)) {
            menu.item("Return to editor", Action::Show, false)?;
        } else {
            return Ok(());
        }
        let point = if pos == Point::new(-1, -1) {
            desktop::cursor()?
        } else {
            pos
        };
        let owner = if matches!(self.stage, Stage::Editing(_)) {
            self.windows.editor
        } else {
            self.windows.panel
        };
        if let Some(action) = menu.show(owner, point) {
            self.command(action)?;
        }
        Ok(())
    }

    pub(super) fn command(&mut self, action: Action) -> Result<()> {
        if self.recording.is_some() {
            return self.recording_action(action);
        }
        if action == Action::Cancel {
            self.cancel();
        } else if action == Action::Show {
            self.show();
        } else if matches!(action, Action::Save | Action::SaveCopy) {
            return self.confirm(action == Action::SaveCopy);
        } else if let Stage::Picking(picker) = &mut self.stage {
            picker.action(action);
            native::redraw(self.windows.picker);
        } else if let Stage::Editing(review) = &mut self.stage {
            review.action(action);
            native::redraw(self.windows.editor);
        } else if matches!(self.stage, Stage::Idle) {
            match action {
                Action::Capture(mode) => return self.request_capture(mode),
                Action::OpenFolder => shell::open_folder(&self.settings.destination()?)?,
                Action::OpenRepository => shell::open_repository()?,
                Action::ScrollLicense(delta) => self.page.scroll_license(delta),
                Action::ChooseFolder => {
                    self.change_folder(self.windows.panel)?;
                }
                Action::ToggleEdit => self.preferences(|s| s.edit = !s.edit)?,
                Action::ToggleQuickRegion => {
                    self.preferences(|s| s.quick_region = !s.quick_region)?
                }
                Action::ToggleClipboard => self.preferences(|s| s.clipboard = !s.clipboard)?,
                Action::Delay => self.choose_delay()?,
                Action::Back => return self.command(Action::Page(self.page.parent())),
                Action::Page(page) => {
                    self.page = page;
                    self.controls = Default::default();
                    if !unsafe { IsWindowVisible(self.windows.panel) }.as_bool() {
                        self.show();
                    }
                }
                Action::Shortcut(mode) => {
                    self.hotkeys.clear();
                    self.recording = Some(Recording::new(mode));
                    self.controls = Default::default();
                }
                Action::ToggleTheme => {
                    self.preferences(|s| {
                        s.theme = if s.theme == Theme::Dark {
                            Theme::Light
                        } else {
                            Theme::Dark
                        }
                    })?;
                    self.windows.set_theme(self.settings.theme);
                }
                Action::Quit => unsafe {
                    PostQuitMessage(0);
                },
                _ => {}
            }
            native::redraw(self.windows.panel);
        }
        Ok(())
    }
}
