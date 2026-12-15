use super::{
    Action, Controls, GOLD, WHITE,
    icons::{Icon, icon},
    shortcut_ui::{Keycaps, recorder},
    stats::draw_stats,
};
use crate::{
    editor::Tool,
    paint::{Painter, Rect, regular, strong},
    shortcuts::Recording,
    storage::{Mode, Settings, Theme},
};

pub const PANEL_WIDTH: i32 = 740;
pub const PANEL_HEIGHT: i32 = 504;
pub(super) const LEFT: f32 = 194.;
pub(super) const WIDTH: f32 = 518.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Capture,
    Shortcuts,
    Stats,
    Settings,
    About,
    License(usize),
}

pub fn delay_label(seconds: u32) -> String {
    if seconds == 0 {
        "No delay".into()
    } else {
        format!("{seconds} seconds")
    }
}

pub struct Panel<'a> {
    pub page: Page,
    pub recording: Option<&'a Recording>,
    pub settings: &'a Settings,
    pub folder: &'a str,
    pub delay: u32,
    pub registered: [bool; 4],
    pub status: &'a str,
}

impl Panel<'_> {
    pub fn draw(&self, p: &Painter, c: &mut Controls) {
        c.start(self.settings.theme);
        let t = c.colors;
        p.clear(t.bg);
        if !matches!(self.page, Page::License(_)) {
            self.navigation(p, c);
        }
        let heading = |title| p.text(Rect::new(LEFT, 19., 350., 43.), title, strong(27), t.ink);
        match self.page {
            Page::Capture => {
                heading("New capture");
                self.capture(p, c)
            }
            Page::Shortcuts => {
                heading("Global shortcuts");
                self.shortcuts(p, c)
            }
            Page::Stats => {
                heading("Statistics");
                draw_stats(p, t, &self.settings.stats)
            }
            Page::Settings => {
                heading("Settings");
                self.settings(p, c)
            }
            Page::About => {
                heading("About");
                super::about::draw(p, c)
            }
            Page::License(start) => super::about::license(p, c, start),
        }
        if let Some(recording) = self.recording {
            // Modal: discard all hit targets behind the scrim.
            c.start(self.settings.theme);
            p.tint(
                Rect::new(0., 0., PANEL_WIDTH as f32, PANEL_HEIGHT as f32),
                0.,
                0x07080e,
                0.68,
            );
            recorder(p, c, recording, self.settings.shortcuts);
        }
        c.finish(p);
    }

    fn navigation(&self, p: &Painter, c: &mut Controls) {
        let t = c.colors;
        p.fill(Rect::new(0., 0., 166., PANEL_HEIGHT as f32), 0., t.rail);
        p.fill(Rect::new(20., 24., 38., 38.), 11., 0x2a2b35);
        icon(p, Icon::Capture(Mode::Region), (39., 43.), 27., WHITE);
        p.text(Rect::new(68., 22., 95., 20.), "Simple", strong(15), t.ink);
        p.text(
            Rect::new(68., 40., 95., 20.),
            "Screenshot",
            strong(15),
            t.ink,
        );
        for (page, label, glyph, y) in [
            (Page::Capture, "Capture", Icon::CaptureTab, 94.),
            (Page::Shortcuts, "Shortcuts", Icon::Key, 142.),
            (Page::Stats, "Statistics", Icon::Stats, 190.),
            (Page::Settings, "Settings", Icon::Settings, 238.),
        ] {
            let r = Rect::new(12., y, 142., 41.);
            let active = self.page == page || (self.page == Page::About && page == Page::Settings);
            let hover = c.add(r, Action::Page(page));
            if active || hover {
                p.fill(r, 8., if active { t.wash } else { t.card });
            }
            let fg = if active {
                t.accent
            } else if hover {
                t.ink
            } else {
                t.muted
            };
            icon(p, glyph, (36., y + 20.5), 20., fg);
            p.text(Rect::new(56., y, 95., 41.), label, strong(14), fg);
        }

        p.fill(Rect::new(21., 387., 124., 1.), 0., t.line);
        for (action, glyph, label, y) in [
            (Action::OpenFolder, Icon::Folder, "Open folder", 399.),
            (Action::Quit, Icon::Power, "Quit app", 443.),
        ] {
            let r = Rect::new(12., y, 142., 40.);
            let hover = c.add(r, action);
            let fg = if hover { t.ink } else { t.muted };
            if hover {
                p.fill(r, 8., t.card);
            }
            icon(p, glyph, (36., y + 20.), 19., fg);
            p.text(Rect::new(56., y, 95., 40.), label, regular(14), fg);
        }
    }

    fn problem(&self, mode: Mode) -> bool {
        self.recording.is_none()
            && self.settings.shortcuts.get(mode).is_some()
            && !self.registered[mode as usize]
    }

    fn capture(&self, p: &Painter, c: &mut Controls) {
        let t = c.colors;
        let timer = Rect::new(578., 23., 134., 36.);
        let hover = c.add(timer, Action::Delay);
        p.fill(timer, 8., if hover { t.raised } else { t.card });
        p.border(timer.inset(0.5), 8., 1., t.line);
        icon(p, Icon::Timer, (597., 41.), 17., t.muted);
        p.text(
            Rect::new(614., 23., 75., 36.),
            &delay_label(self.delay),
            strong(13),
            t.ink,
        );
        icon(p, Icon::Down, (692., 41.), 15., t.muted);

        let group = Rect::new(LEFT, 205., WIDTH, 234.);
        p.fill(group, 12., t.card);
        p.border(group.inset(0.5), 12., 1., t.line);
        for mode in Mode::ALL {
            let main = mode == Mode::Region;
            let row = if main {
                Rect::new(LEFT, 84., WIDTH, 107.)
            } else {
                Rect::new(
                    LEFT + 1.,
                    206. + (mode as u8 - 1) as f32 * 77.,
                    WIDTH - 2.,
                    77.,
                )
            };
            let mid = row.center().1;
            let caps = Keycaps::new(p, self.settings.shortcuts.get(mode), 12, 207.);
            let keys = Rect::new(
                row.right() - caps.width - 29.,
                mid - 20.,
                caps.width + 18.,
                40.,
            );
            let action = Action::Capture(mode);
            let over = c.add(row, action);
            let edit = c.add(keys, Action::Shortcut(mode));

            let (x, ink, muted) = if main {
                p.fill(row, 12., if over { t.button_hover } else { t.button });
                landscape(p, LEFT + 19., mid - 36.);
                (LEFT + 141., t.on_button, 0x514024)
            } else {
                if over {
                    p.fill(row.inset(4.), 8., t.raised);
                }
                if mode != Mode::All {
                    p.fill(
                        Rect::new(LEFT + 20., row.bottom(), WIDTH - 40., 1.),
                        0.,
                        t.line,
                    );
                }
                let index = mode as usize - 1;
                let glyph = match self.settings.theme {
                    Theme::Dark => [0xb4afff, 0x79d9cc, 0x92c4ff][index],
                    Theme::Light => [0x6256b1, 0x176f6c, 0x316ca4][index],
                };
                icon(p, Icon::Capture(mode), (LEFT + 37., mid), 25., glyph);
                (LEFT + 69., t.ink, t.muted)
            };
            let desc = match mode {
                Mode::Region if self.settings.quick_region => "Save on release",
                Mode::Region => "Select and annotate",
                Mode::Window => "Choose an open window",
                Mode::Screen => "Display under the pointer",
                Mode::All => "All displays in one image",
            };
            let width = keys.x - x - 5.;
            p.text(
                Rect::new(x, mid - 26., width, 28.),
                mode.label(),
                strong(if main { 21 } else { 16 }),
                ink,
            );
            p.text(Rect::new(x, mid + 2., width, 24.), desc, regular(13), muted);
            if edit {
                p.tint(keys, 7., if main { t.on_button } else { t.accent }, 0.12);
            }
            caps.draw(p, t, keys, main, self.problem(mode));
        }

        let (glyph, text, color) = match c.hover.or(c.focus) {
            Some(Action::Shortcut(mode)) => (
                Icon::Key,
                format!("Change the global shortcut for {}", mode.label()),
                t.accent,
            ),
            Some(Action::Capture(Mode::Region)) => (
                Icon::Tool(Tool::Pen),
                "Draw or redact directly on the frozen desktop.".into(),
                t.muted,
            ),
            Some(Action::Delay) => (
                Icon::Timer,
                "Give yourself time to open a menu before capture.".into(),
                t.muted,
            ),
            _ if !self.status.is_empty() => (Icon::Check, self.status.into(), t.muted),
            _ if Mode::ALL.into_iter().any(|m| self.problem(m)) => (
                Icon::Key,
                "A shortcut is unavailable. Click the highlighted keys to change it.".into(),
                t.warning,
            ),
            _ => (Icon::Key, "Click a shortcut to change it.".into(), t.quiet),
        };
        icon(p, glyph, (LEFT + 11., 471.), 18., color);
        p.text(
            Rect::new(LEFT + 29., 450., WIDTH - 29., 42.),
            &text,
            regular(13),
            color,
        );
    }

    fn shortcuts(&self, p: &Painter, c: &mut Controls) {
        let t = c.colors;
        p.text(
            Rect::new(LEFT, 61., WIDTH, 27.),
            "Choose a capture mode to record, replace or clear its shortcut.",
            regular(14),
            t.muted,
        );
        let group = Rect::new(LEFT, 109., WIDTH, 314.);
        p.fill(group, 12., t.card);
        p.border(group.inset(0.5), 12., 1., t.line);
        for mode in Mode::ALL {
            let r = Rect::new(LEFT + 1., 110. + mode as u8 as f32 * 78., WIDTH - 2., 78.);
            let mid = r.center().1;
            let key = self.settings.shortcuts.get(mode);
            let hover = c.add(r, Action::Shortcut(mode));
            if hover {
                p.fill(r.inset(4.), 8., t.raised);
            }
            if mode != Mode::All {
                p.fill(
                    Rect::new(LEFT + 20., r.bottom(), WIDTH - 40., 1.),
                    0.,
                    t.line,
                );
            }
            icon(
                p,
                Icon::Capture(mode),
                (LEFT + 37., mid),
                22.,
                if hover { t.accent } else { t.muted },
            );
            let conflict = self.problem(mode);
            let offset = if conflict { -10. } else { 0. };
            p.text(
                Rect::new(LEFT + 66., mid - 16. + offset, 144., 32.),
                mode.label(),
                strong(16),
                t.ink,
            );
            if conflict {
                p.text(
                    Rect::new(LEFT + 66., mid + 2., 170., 24.),
                    "Unavailable",
                    regular(13),
                    t.warning,
                );
            }
            let caps = Keycaps::new(p, key, 13, 253.);
            caps.draw(
                p,
                t,
                Rect::new(r.right() - caps.width - 54., mid - 20., caps.width, 40.),
                false,
                conflict,
            );
            icon(
                p,
                Icon::Arrow,
                (r.right() - 25., mid),
                15.,
                if hover { t.accent } else { t.quiet },
            );
        }
        icon(p, Icon::Key, (LEFT + 11., 461.), 18., t.quiet);
        p.text(
            Rect::new(LEFT + 29., 444., WIDTH - 29., 34.),
            "Shortcuts stay active while the app is in the system tray.",
            regular(13),
            t.quiet,
        );
    }

    fn settings(&self, p: &Painter, c: &mut Controls) {
        let t = c.colors;
        let about = Rect::new(612., 23., 100., 36.);
        let hover = c.add(about, Action::Page(Page::About));
        p.fill(about, 8., if hover { t.raised } else { t.card });
        p.border(about.inset(0.5), 8., 1., t.line);
        icon(p, Icon::Info, (634., 41.), 17., t.muted);
        p.text(Rect::new(651., 23., 56., 36.), "About", strong(13), t.ink);
        let folder = Rect::new(LEFT, 84., WIDTH, 89.);
        p.fill(folder, 12., t.card);
        p.border(folder.inset(0.5), 12., 1., t.line);
        icon(p, Icon::Folder, (LEFT + 35., 128.), 22., t.accent);
        p.text(
            Rect::new(LEFT + 61., 100., 190., 28.),
            "Save folder",
            strong(16),
            t.ink,
        );
        p.text(
            Rect::new(LEFT + 61., 128., 330., 26.),
            self.folder,
            regular(13),
            t.muted,
        );
        c.button(
            p,
            Rect::new(folder.right() - 109., 111., 90., 35.),
            Action::ChooseFolder,
            "Change…",
            false,
        );
        let group = Rect::new(LEFT, 189., WIDTH, 290.);
        p.fill(group, 12., t.card);
        p.border(group.inset(0.5), 12., 1., t.line);
        for (i, (action, glyph, title, desc, active)) in [
            (
                Action::ToggleClipboard,
                Icon::Clipboard,
                "Copy to clipboard",
                "Copy the finished image whenever you save.",
                self.settings.clipboard,
            ),
            (
                Action::ToggleQuickRegion,
                Icon::Capture(Mode::Region),
                "Save region on release",
                "Annotate first, then drag a region to save it.",
                self.settings.quick_region,
            ),
            (
                Action::ToggleEdit,
                Icon::Tool(Tool::Pen),
                "Review window and screen captures",
                "Open the editor before saving these captures.",
                self.settings.edit,
            ),
            (
                Action::ToggleTheme,
                Icon::Sun,
                "Dark mode",
                "Use a dark panel, toolbar and editor.",
                self.settings.theme == Theme::Dark,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 190. + 72. * i as f32;
            let r = Rect::new(LEFT + 1., y, WIDTH - 2., 72.);
            let hover = c.add(r, action);
            if hover {
                p.fill(r.inset(4.), 9., t.raised);
            }
            if i > 0 {
                p.fill(Rect::new(LEFT + 20., y, WIDTH - 40., 1.), 0., t.line);
            }
            icon(p, glyph, (LEFT + 35., y + 36.), 21., t.muted);
            p.text(
                Rect::new(LEFT + 61., y + 9., 365., 29.),
                title,
                strong(15),
                t.ink,
            );
            p.text(
                Rect::new(LEFT + 61., y + 37., 365., 25.),
                desc,
                regular(13),
                t.muted,
            );
            let x = r.right() - 65.;
            p.fill(
                Rect::new(x, y + 24., 44., 24.),
                12.,
                if active { t.button } else { t.quiet },
            );
            p.dot(
                (x + if active { 32. } else { 12. }, y + 36.),
                8.,
                if active { t.on_button } else { WHITE },
            );
        }
    }
}

// A tiny sunset viewed through the selection brackets. All geometry is
// vector artwork so it stays sharp at fractional display scales.
fn landscape(p: &Painter, x: f32, y: f32) {
    let at = |a: f32, b: f32| (x + a, y + b);
    let polygon = |points: &[(f32, f32)], color| {
        p.polygon(
            &points.iter().map(|&(a, b)| at(a, b)).collect::<Vec<_>>(),
            color,
        );
    };
    let night = 0x29273e;
    p.fill(Rect::new(x + 6., y + 6., 93., 60.), 6., night);
    p.dot(at(66., 32.), 15., GOLD);
    for (a, b) in [(23., 19.), (35., 29.), (82., 15.), (49., 13.), (14., 33.)] {
        p.dot(at(a, b), 1.2, 0xfff0cc);
    }
    polygon(
        &[
            (7., 53.),
            (30., 28.),
            (48., 45.),
            (61., 37.),
            (73., 47.),
            (99., 28.),
            (99., 59.),
            (7., 58.),
        ],
        0x9287de,
    );
    polygon(
        &[
            (6., 45.),
            (20., 36.),
            (41., 51.),
            (52., 43.),
            (73., 57.),
            (99., 37.),
            (99., 61.),
            (6., 61.),
        ],
        0x615993,
    );
    polygon(
        &[
            (6., 49.),
            (23., 57.),
            (37., 53.),
            (59., 58.),
            (74., 49.),
            (99., 54.),
            (99., 60.),
            (96., 64.),
            (10., 64.),
            (6., 61.),
        ],
        night,
    );
    for (a, b, dx, dy) in [
        (0., 0., 1., 1.),
        (105., 0., -1., 1.),
        (0., 72., 1., -1.),
        (105., 72., -1., -1.),
    ] {
        p.line(at(a, b - 1.25 * dy), at(a, b + 13. * dy), 2.5, night);
        p.line(at(a, b), at(a + 14. * dx, b), 2.5, night);
    }
    polygon(
        &[
            (82., 49.),
            (104., 60.),
            (95., 63.),
            (100., 73.),
            (94., 76.),
            (89., 66.),
            (82., 73.),
        ],
        night,
    );
    polygon(
        &[
            (84., 52.),
            (99., 60.),
            (92., 62.),
            (97., 72.),
            (95., 73.),
            (90., 63.),
            (84., 69.),
        ],
        WHITE,
    );
}
