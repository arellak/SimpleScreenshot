use super::{App, Stage};
use crate::{
    desktop,
    frame::Point,
    native,
    shell::{self, Menu},
    storage::{Mode, Settings, Shortcuts},
    ui::{Action, delay_label},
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

    fn choose_shortcuts(&mut self) -> Result<()> {
        let mut menu = Menu::new()?;
        for set in Shortcuts::ALL {
            let label = if set == Shortcuts::Off {
                "Off".into()
            } else {
                format!("{} + 1–4", set.label())
            };
            menu.item(&label, set, set == self.settings.shortcuts)?;
        }
        if let Some(value) = menu.show(self.windows.panel, self.menu_position(Action::Shortcuts)?) {
            self.preferences(|s| s.shortcuts = value)?;
            self.hotkeys.set(value);
        }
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
        let mut menu = Menu::new()?;
        if matches!(self.stage, Stage::Waiting(_)) {
            menu.item("Cancel pending capture", Action::Cancel, false)?;
        } else if matches!(self.stage, Stage::Idle) {
            for mode in Mode::ALL {
                let mut label = mode.label().to_string();
                if self.hotkeys.registered[mode as usize] {
                    label.push('\t');
                    label.push_str(&self.settings.shortcuts.combination(mode));
                }
                menu.item(&label, Action::Capture(mode), false)?;
            }
            menu.separator()?;
            menu.item("Edit before saving", Action::ToggleEdit, self.settings.edit)?;
            menu.item(
                "Copy to clipboard",
                Action::ToggleClipboard,
                self.settings.clipboard,
            )?;
            menu.separator()?;
            menu.item("Open save folder", Action::OpenFolder, false)?;
            menu.item("Settings and statistics", Action::Show, false)?;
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
        if action == Action::Cancel {
            self.cancel();
        } else if action == Action::Show {
            self.show();
        } else if let Stage::Editing(review) = &mut self.stage {
            if action == Action::Save {
                return self.confirm(false);
            }
            review.action(action);
            native::redraw(self.windows.editor);
        } else if matches!(self.stage, Stage::Idle) {
            match action {
                Action::Capture(mode) => return self.request_capture(mode),
                Action::OpenFolder => shell::open_folder(&self.settings.destination()?)?,
                Action::ChooseFolder => {
                    self.change_folder(self.windows.panel)?;
                }
                Action::ToggleEdit => self.preferences(|s| s.edit = !s.edit)?,
                Action::ToggleClipboard => self.preferences(|s| s.clipboard = !s.clipboard)?,
                Action::Shortcuts => self.choose_shortcuts()?,
                Action::Delay => self.choose_delay()?,
                Action::Stats => {
                    self.details = !self.details;
                    self.controls = Default::default();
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
