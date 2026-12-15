use super::{
    Action, Controls, DEEP, INK, LINE, MINT, PAPER, SUBTLE, TEAL, WHITE,
    icons::{Icon, icon},
};
use crate::{
    editor::Tool,
    paint::{Painter, Rect, regular, strong},
    storage::{Mode, Statistics, timestamp},
};

pub fn draw_stats(p: &Painter, c: &mut Controls, stats: &Statistics) {
    c.start();
    p.clear(PAPER);
    p.text(
        Rect::new(22., 11., 380., 40.),
        "Capture statistics",
        strong(24),
        INK,
    );
    c.button(
        p,
        Rect::new(472., 16., 98., 32.),
        Action::Stats,
        "‹  Back",
        false,
    );
    p.fill(Rect::new(22., 64., 548., 101.), 12., DEEP);
    let bytes = stats.bytes as f64;
    let size = if bytes < 1024. {
        format!("{} B", stats.bytes)
    } else if bytes < 1024. * 1024. {
        format!("{:.1} KiB", bytes / 1024.)
    } else if bytes < 1024. * 1024. * 1024. {
        format!("{:.1} MiB", bytes / (1024. * 1024.))
    } else {
        format!("{:.1} GiB", bytes / (1024. * 1024. * 1024.))
    };
    for (i, (label, value)) in [
        ("Saved today", stats.today(&timestamp().0).to_string()),
        ("Total saved", stats.saved.to_string()),
        ("PNGs written", size),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 26. + 180. * i as f32;
        if i > 0 {
            p.tint(Rect::new(x, 88., 1., 53.), 0., WHITE, 0.22);
        }
        p.text(
            Rect::new(x, 80., 180., 39.),
            &value,
            strong(26).center(),
            WHITE,
        );
        p.text(
            Rect::new(x, 119., 180., 24.),
            label,
            regular(13).center(),
            0xd4f2e9,
        );
    }

    let group = Rect::new(22., 183., 548., 234.);
    p.fill(group, 12., WHITE);
    p.border(group.inset(0.5), 12., 1., LINE);
    p.text(
        Rect::new(43., 196., 400., 27.),
        "Saved by capture mode",
        strong(16),
        INK,
    );
    for mode in Mode::ALL {
        let y = 251. + 44. * mode as usize as f32;
        let count = stats.by_mode[mode as usize];
        let fraction = (count as f32 / stats.saved.max(1) as f32).min(1.);
        icon(p, Icon::Capture(mode), (54., y), 20., TEAL);
        p.text(
            Rect::new(78., y - 14., 91., 28.),
            mode.label(),
            regular(14),
            INK,
        );
        p.fill(Rect::new(174., y - 4., 302., 8.), 4., PAPER);
        if count > 0 {
            p.fill(
                Rect::new(174., y - 4., (302. * fraction).max(3.), 8.),
                4.,
                TEAL,
            );
        }
        p.text(
            Rect::new(479., y - 14., 77., 28.),
            &count.to_string(),
            strong(14).center(),
            INK,
        );
    }
    for (x, glyph, label, count) in [
        (
            22.,
            Icon::Tool(Tool::SafeBlur),
            "With safe blur",
            stats.protected,
        ),
        (303., Icon::Clipboard, "Copied", stats.copied),
    ] {
        p.fill(Rect::new(x, 434., 267., 60.), 10., MINT);
        icon(p, glyph, (x + 30., 464.), 20., TEAL);
        p.text(Rect::new(x + 52., 448., 130., 32.), label, strong(14), DEEP);
        p.text(
            Rect::new(x + 178., 444., 84., 40.),
            &count.to_string(),
            strong(20).center(),
            DEEP,
        );
    }

    p.text(
        Rect::new(22., 505., 548., 35.),
        "Counts include successful saves across all folders on this PC.",
        regular(12),
        SUBTLE,
    );
    c.finish(p);
}
