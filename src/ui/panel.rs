use super::{
    Action, Controls, DEEP, INK, LINE, MINT, PAPER, RUST, SUBTLE, TEAL, WHITE,
    icons::{Icon, icon},
};
use crate::{
    paint::{Painter, Rect, regular, strong},
    storage::{Mode, Settings, Shortcuts, timestamp},
};

pub const PANEL_WIDTH: i32 = 592;
pub const PANEL_HEIGHT: i32 = 550;

pub fn delay_label(seconds: u32) -> String {
    if seconds == 0 {
        "No delay".into()
    } else {
        format!("{seconds} seconds")
    }
}

pub struct Panel<'a> {
    pub settings: &'a Settings,
    pub folder: &'a str,
    pub delay: u32,
    pub registered: [bool; 4],
    pub status: &'a str,
}

impl Panel<'_> {
    pub fn draw(&self, p: &Painter, controls: &mut Controls) {
        controls.start();
        p.clear(PAPER);
        p.text(
            Rect::new(22., 11., 325., 40.),
            "New capture",
            strong(24),
            INK,
        );
        let timer = Rect::new(440., 16., 130., 32.);
        let over = controls.add(timer, Action::Delay);
        p.fill(timer, 7., if over { MINT } else { WHITE });
        p.border(timer.inset(0.5), 7., 1., if over { TEAL } else { LINE });
        icon(p, Icon::Timer, (459., 32.), 18., TEAL);
        p.text(
            Rect::new(476., 16., 74., 32.),
            &delay_label(self.delay),
            strong(13),
            INK,
        );
        icon(p, Icon::Down, (553., 32.), 16., SUBTLE);
        self.modes(p, controls);
        self.settings(p, controls);
        self.metrics(p, controls);
        let message = match controls.hover.or(controls.focus) {
            Some(Action::Capture(Mode::Region)) => "Drag across the screen to select an area.",
            Some(Action::Capture(Mode::Window)) => {
                "Click a window to capture it, including parts behind other windows."
            }
            Some(Action::Capture(Mode::Screen)) => "Capture the display under your pointer.",
            Some(Action::Capture(Mode::All)) => "Combine all connected displays into one image.",
            Some(Action::Delay) => "Choose a delay to give yourself time to open a menu.",
            _ if self.status.is_empty() => "Closing this window keeps the app in the system tray.",
            _ => self.status,
        };
        p.text(
            Rect::new(23., 509., 460., 32.),
            message,
            regular(12),
            SUBTLE,
        );
        let quit = Rect::new(490., 510., 80., 30.);
        if controls.add(quit, Action::Quit) {
            p.fill(quit, 6., 0xf7e5df);
        }
        p.text(
            quit,
            "Quit app",
            strong(13).center(),
            if controls.hover == Some(Action::Quit) {
                RUST
            } else {
                SUBTLE
            },
        );
        controls.finish(p);
    }

    fn modes(&self, p: &Painter, controls: &mut Controls) {
        for (i, mode) in Mode::ALL.into_iter().enumerate() {
            let r = Rect::new(22. + 140. * i as f32, 64., 128., 105.);
            let active = mode == Mode::Region;
            let hover = controls.add(r, Action::Capture(mode));
            let (bg, title, caption) = match (active, hover) {
                (true, false) => (TEAL, WHITE, 0xd4f2e9),
                (true, true) => (DEEP, WHITE, 0xe1fff6),
                (false, true) => (MINT, DEEP, DEEP),
                (false, false) => (WHITE, INK, SUBTLE),
            };
            p.fill(r, 12., bg);
            if !active {
                p.border(r.inset(0.5), 12., 1., if hover { TEAL } else { LINE });
            }
            let keys = self.settings.shortcuts;
            let local = keys == Shortcuts::Off;
            let center_y = if local { 99. } else { 92. };
            icon(
                p,
                Icon::Capture(mode),
                (r.center().0, center_y),
                28.,
                if active { WHITE } else { TEAL },
            );
            p.text(
                Rect::new(r.x, center_y + 15., r.w, 25.),
                mode.label(),
                strong(15).center(),
                title,
            );
            if !local {
                let bound = self.registered[i];
                let hint = if bound {
                    keys.combination(mode)
                } else {
                    "Key in use".into()
                };
                let color = if bound {
                    caption
                } else if active {
                    0xffdd9b
                } else {
                    RUST
                };
                p.text(
                    Rect::new(r.x, 134., r.w, 21.),
                    &hint,
                    regular(12).center(),
                    color,
                );
            }
        }
    }

    fn settings(&self, p: &Painter, controls: &mut Controls) {
        let group = Rect::new(22., 187., 548., 244.);
        p.fill(group, 12., WHITE);
        p.border(group.inset(0.5), 12., 1., LINE);
        for y in [253.5, 315.5, 377.5] {
            p.line((40., y), (552., y), 1., LINE);
        }
        icon(p, Icon::Folder, (49., 220.), 21., TEAL);
        p.text(
            Rect::new(73., 198., 285., 22.),
            "Save folder",
            strong(14),
            INK,
        );
        p.text(
            Rect::new(73., 220., 306., 20.),
            self.folder,
            regular(12),
            SUBTLE,
        );
        controls.button(
            p,
            Rect::new(390., 204., 66., 32.),
            Action::OpenFolder,
            "Open",
            false,
        );
        controls.button(
            p,
            Rect::new(464., 204., 87., 32.),
            Action::ChooseFolder,
            "Change…",
            false,
        );

        for (y, glyph, action, enabled, label, detail) in [
            (
                284.,
                Icon::Tool(crate::editor::Tool::Pen),
                Action::ToggleEdit,
                self.settings.edit,
                "Edit before saving",
                if self.settings.edit {
                    "Review and redact before anything is saved."
                } else {
                    "Save immediately without opening the editor."
                },
            ),
            (
                346.,
                Icon::Clipboard,
                Action::ToggleClipboard,
                self.settings.clipboard,
                "Copy to clipboard",
                "Copy the finished image when it’s saved.",
            ),
        ] {
            let row = Rect::new(29., y - 27., 534., 54.);
            if controls.add(row, action) {
                p.fill(row, 7., PAPER);
            }
            icon(p, glyph, (49., y), 21., TEAL);
            p.text(Rect::new(73., y - 22., 410., 22.), label, strong(14), INK);
            p.text(Rect::new(73., y, 410., 20.), detail, regular(12), SUBTLE);
            p.fill(
                Rect::new(509., y - 11., 42., 22.),
                11.,
                if enabled { TEAL } else { 0x879693 },
            );
            p.dot((if enabled { 540. } else { 520. }, y), 8., WHITE);
        }

        icon(p, Icon::Key, (49., 404.), 21., TEAL);
        let keys = self.settings.shortcuts;
        let conflict = keys != Shortcuts::Off && self.registered.contains(&false);
        p.text(
            Rect::new(73., if conflict { 383. } else { 392. }, 276., 23.),
            "Global shortcuts",
            strong(14),
            INK,
        );
        if conflict {
            p.text(
                Rect::new(73., 404., 300., 18.),
                "A shortcut is busy. Try another combination.",
                regular(12),
                RUST,
            );
        }
        let menu = Rect::new(384., 388., 167., 32.);
        let hover = controls.add(menu, Action::Shortcuts);
        p.fill(menu, 7., if hover { MINT } else { WHITE });
        p.border(menu.inset(0.5), 7., 1., if hover { TEAL } else { LINE });
        let value = if keys == Shortcuts::Off {
            "Off".into()
        } else {
            format!("{} + 1–4", keys.label())
        };
        p.text(
            Rect::new(389., 388., 134., 32.),
            &value,
            strong(13).center(),
            INK,
        );
        icon(p, Icon::Down, (534., 404.), 16., SUBTLE);
    }

    fn metrics(&self, p: &Painter, controls: &mut Controls) {
        let stats = &self.settings.stats;
        let r = Rect::new(22., 447., 548., 55.);
        let hover = controls.add(r, Action::Stats);
        if hover {
            p.fill(r, 9., MINT);
        }
        for (i, (label, n)) in [
            ("Today", stats.today(&timestamp().0)),
            ("Saved", stats.saved),
            ("Redacted", stats.protected),
            ("Copied", stats.copied),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 22. + i as f32 * 110.;
            if i > 0 {
                p.line((x, 457.), (x, 492.), 1., LINE);
            }
            p.text(
                Rect::new(x, 447., 110., 29.),
                &n.to_string(),
                strong(20).center(),
                INK,
            );
            p.text(
                Rect::new(x, 476., 110., 20.),
                label,
                regular(12).center(),
                SUBTLE,
            );
        }
        p.text(
            Rect::new(463., 447., 107., 55.),
            "Details  ›",
            strong(13).center(),
            TEAL,
        );
    }
}
