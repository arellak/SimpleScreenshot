use super::{
    Action, Controls, Page, WHITE,
    icons::{Icon, icon},
    panel::{LEFT, WIDTH},
};
use crate::{
    paint::{Font, Painter, Rect, monospace, regular, strong},
    storage::{APP_NAME, Mode},
};
use std::sync::LazyLock;

// The standalone executable can show the same license as the source tree,
// even when the user has moved it out of the portable ZIP.
const LICENSE: &str = include_str!("../../LICENSE");
static LINES: LazyLock<Vec<&str>> = LazyLock::new(|| LICENSE.lines().collect());
const VISIBLE: usize = 17;
const LINE_WIDTH: f32 = 648.;

fn license_font(p: &Painter) -> Font {
    // GDI rounds the cell width to whole pixels at each DPI. Fit the widest
    // line in the entire document so the font stays the same while scrolling.
    static LONGEST: LazyLock<&str> = LazyLock::new(|| {
        LICENSE
            .lines()
            .max_by_key(|line| line.len())
            .unwrap_or_default()
    });
    (11..=15)
        .rev()
        .map(monospace)
        .find(|&font| p.text_width(*LONGEST, font) <= LINE_WIDTH)
        .unwrap_or_else(|| monospace(10))
}

impl Page {
    pub const LICENSE_STEP: i32 = VISIBLE as i32;

    pub fn scroll_license(&mut self, delta: i32) {
        if let Page::License(start) = self {
            *start = start
                .saturating_add_signed(delta as isize)
                .min(LINES.len().saturating_sub(VISIBLE));
        }
    }

    pub fn parent(self) -> Self {
        match self {
            Self::License(_) => Self::About,
            Self::About => Self::Settings,
            _ => Self::Capture,
        }
    }
}

pub(super) fn draw(p: &Painter, c: &mut Controls) {
    let t = c.colors;
    c.button(
        p,
        Rect::new(572., 23., 140., 36.),
        Action::Back,
        "Back to Settings",
        false,
    );
    p.fill(Rect::new(LEFT, 84., 58., 58.), 16., 0x2a2b35);
    icon(
        p,
        Icon::Capture(Mode::Region),
        (LEFT + 29., 113.),
        40.,
        WHITE,
    );
    p.text(
        Rect::new(LEFT + 76., 83., 414., 32.),
        APP_NAME,
        strong(21),
        t.ink,
    );
    p.text(
        Rect::new(LEFT + 76., 115., 414., 26.),
        concat!("Version ", env!("CARGO_PKG_VERSION"), "   ·   Windows"),
        regular(14),
        t.muted,
    );

    let links = Rect::new(LEFT, 168., WIDTH, 162.);
    p.fill(links, 12., t.card);
    p.border(links.inset(0.5), 12., 1., t.line);
    p.fill(Rect::new(LEFT + 20., 249., WIDTH - 40., 1.), 0., t.line);
    for (y, glyph, title, detail, action, arrow) in [
        (
            169.,
            Icon::Code,
            "GitHub repository",
            crate::REPOSITORY.trim_start_matches("https://"),
            Action::OpenRepository,
            Icon::External,
        ),
        (
            249.,
            Icon::Document,
            "GNU General Public License v3.0",
            concat!(env!("CARGO_PKG_LICENSE"), "   ·   Read the full license"),
            Action::Page(Page::License(0)),
            Icon::Arrow,
        ),
    ] {
        let row = Rect::new(LEFT + 1., y, WIDTH - 2., 80.);
        let hover = c.add(row, action);
        if hover {
            p.fill(row.inset(4.), 8., t.raised);
        }
        icon(p, glyph, (LEFT + 36., y + 40.), 23., t.accent);
        p.text(
            Rect::new(LEFT + 65., y + 13., 389., 29.),
            title,
            strong(16),
            t.ink,
        );
        p.text(
            Rect::new(LEFT + 65., y + 41., 389., 24.),
            detail,
            regular(13),
            t.muted,
        );
        icon(
            p,
            arrow,
            (row.right() - 30., y + 40.),
            18.,
            if hover { t.accent } else { t.muted },
        );
    }

    p.text(
        Rect::new(LEFT, 352., WIDTH, 29.),
        "Privacy and notices",
        strong(16),
        t.ink,
    );
    for (index, line) in [
        "SimpleScreenshot saves images locally and collects no telemetry.",
        "The portable ZIP includes the source code and third-party notices.",
        "This software is distributed without warranty.",
    ]
    .iter()
    .enumerate()
    {
        p.text(
            Rect::new(LEFT, 388. + index as f32 * 25., WIDTH, 24.),
            line,
            regular(14),
            t.muted,
        );
    }
}

pub(super) fn license(p: &Painter, c: &mut Controls, start: usize) {
    let t = c.colors;
    p.text(
        Rect::new(24., 14., 394., 40.),
        "GNU General Public License",
        strong(22),
        t.ink,
    );
    p.text(
        Rect::new(348., 16., 200., 38.),
        env!("CARGO_PKG_LICENSE"),
        regular(13),
        t.muted,
    );
    c.button(
        p,
        Rect::new(588., 17., 128., 35.),
        Action::Back,
        "Back to About",
        false,
    );

    let body = Rect::new(24., 68., 692., 368.);
    p.fill(body, 12., t.card);
    p.border(body.inset(0.5), 12., 1., t.line);
    let font = license_font(p);
    for (i, line) in LINES.iter().skip(start).take(VISIBLE).enumerate() {
        p.text(
            Rect::new(46., 82. + 20. * i as f32, LINE_WIDTH, 20.),
            line,
            font,
            t.ink,
        );
    }

    let end = (start + VISIBLE).min(LINES.len());
    p.text(
        Rect::new(24., 448., 330., 38.),
        &format!("Lines {}–{} of {}", start + 1, end, LINES.len()),
        regular(13),
        t.muted,
    );
    for (x, label, delta, enabled) in [
        (490., "Previous", -Page::LICENSE_STEP, start > 0),
        (607., "Next", Page::LICENSE_STEP, end < LINES.len()),
    ] {
        let r = Rect::new(x, 450., 109., 35.);
        if enabled {
            c.button(p, r, Action::ScrollLicense(delta), label, false);
        } else {
            p.text(r, label, strong(13).center(), t.quiet);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn license_reader_covers_every_line_and_stays_within_the_document() {
        let mut page = Page::License(0);
        let mut end = 0;
        while end < LINES.len() {
            let Page::License(start) = page else {
                unreachable!()
            };
            assert!(start <= end && start + VISIBLE > end);
            end = start + VISIBLE;
            page.scroll_license(Page::LICENSE_STEP);
        }
        page.scroll_license(i32::MAX);
        assert_eq!(page, Page::License(LINES.len() - VISIBLE));
        page.scroll_license(i32::MIN);
        assert_eq!(page, Page::License(0));
        assert_eq!(page.parent().parent(), Page::Settings);
    }

    #[test]
    fn full_license_fits_without_trimming() -> anyhow::Result<()> {
        use crate::{desktop::Surface, frame::Area};

        let p = Painter::new()?;
        let surface = Surface::new(32, 32)?;
        for dpi in [0.8, 1., 1.25, 1.5, 1.75, 2., 2.25, 2.5, 3.] {
            p.paint(surface.dc, Area::new(0, 0, 32, 32), dpi, |p, _| {
                let font = license_font(p);
                for line in LINES.iter() {
                    assert!(
                        p.text_width(line, font) <= LINE_WIDTH,
                        "Clipped license line at {dpi}x, {line}"
                    );
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}
