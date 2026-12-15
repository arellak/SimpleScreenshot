mod about;
mod icons;
mod palette;
mod panel;
mod picker;
mod review;
mod shortcut_ui;
mod stats;
#[cfg(test)]
mod tests;
mod toolbar;

use palette::Palette;
pub use panel::{PANEL_HEIGHT, PANEL_WIDTH, Page, Panel, delay_label};
pub use picker::Picker;
pub use review::Review;

use crate::{
    editor::{Editor, Tool},
    paint::{Painter, Pos, Rect, strong},
    storage::{Mode, Theme},
};

const WHITE: u32 = 0xffffff;
const GOLD: u32 = 0xffcf68;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Capture(Mode),
    Delay,
    ChooseFolder,
    OpenFolder,
    OpenRepository,
    ScrollLicense(i32),
    ToggleClipboard,
    ToggleEdit,
    ToggleQuickRegion,
    ToggleTheme,
    Page(Page),
    Back,
    Shortcut(Mode),
    ToggleModifier(u32),
    PickKey,
    ApplyShortcut,
    ClearShortcut,
    DefaultShortcut,
    Show,
    Quit,
    Select,
    MoveToolbar,
    ToggleToolbar,
    SelectAll,
    ClearSelection,
    Tool(Tool),
    Color(u32),
    Weight(u8),
    Undo,
    Redo,
    Zoom(i8),
    Fit,
    Cancel,
    Save,
    SaveCopy,
}

impl Editor {
    fn ui_action(&mut self, action: Action) {
        match action {
            Action::Tool(t) => self.tool = t,
            Action::Color(c) => self.color = c,
            Action::Weight(w) => self.weight = w,
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            _ => {}
        }
    }
}

#[derive(Default)]
pub struct Controls {
    colors: Palette,
    targets: Vec<(Rect, Action)>,
    pub hover: Option<Action>,
    pub pressed: Option<Action>,
    pub focus: Option<Action>,
}

impl Controls {
    pub fn hit(&self, pos: Pos) -> Option<Action> {
        self.targets
            .iter()
            .rev() // A shortcut button can sit on top of a capture row.
            .find(|(r, _)| r.contains(pos))
            .map(|(_, a)| *a)
    }

    pub fn anchor(&self, action: Action) -> Option<Pos> {
        self.targets
            .iter()
            .find(|(_, a)| *a == action)
            .map(|(r, _)| (r.x, r.bottom()))
    }

    pub fn tab(&mut self, backward: bool) {
        let n = self.targets.len();
        if n == 0 {
            return;
        }
        let current = self
            .targets
            .iter()
            .position(|(_, a)| Some(*a) == self.focus);
        let next = match (current, backward) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), true) => (i + n - 1) % n,
            (Some(i), false) => (i + 1) % n,
        };
        self.focus = Some(self.targets[next].1);
    }

    fn start(&mut self, theme: Theme) {
        self.colors = theme.palette();
        self.targets.clear();
    }

    fn add(&mut self, r: Rect, action: Action) -> bool {
        self.targets.push((r, action));
        self.hover == Some(action)
    }

    fn finish(&mut self, p: &Painter) {
        if let Some((r, _)) = self.targets.iter().find(|(_, a)| Some(*a) == self.focus) {
            p.border(r.inset(-1.5), 8., 2., self.colors.accent);
        } else {
            self.focus = None;
        }
    }

    fn button(&mut self, p: &Painter, r: Rect, action: Action, label: &str, primary: bool) {
        let hover = self.add(r, action);
        let t = self.colors;
        let (bg, fg) = match (primary, hover) {
            (true, false) => (t.button, t.on_button),
            (true, true) => (t.button_hover, t.on_button),
            (false, true) => (t.wash, t.accent),
            (false, false) => (t.raised, t.ink),
        };
        p.fill(r, 7., bg);
        if !primary {
            p.border(r.inset(0.5), 7., 1., if hover { t.accent } else { t.line });
        }
        p.text(r, label, strong(13).center(), fg);
    }
}
