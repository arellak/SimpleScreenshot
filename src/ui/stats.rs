use super::{
    Palette,
    icons::{Icon, icon},
    panel::{LEFT, WIDTH},
};
use crate::{
    editor::Tool,
    paint::{Painter, Rect, regular, strong},
    storage::{Mode, Statistics, timestamp},
};

pub(super) fn draw_stats(p: &Painter, t: Palette, stats: &Statistics) {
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
    let totals = Rect::new(LEFT, 83., WIDTH, 95.);
    p.fill(totals, 12., t.card);
    p.border(totals.inset(0.5), 12., 1., t.line);
    for (i, (label, value)) in [
        ("Saved today", stats.today(&timestamp().0).to_string()),
        ("Total saved", stats.saved.to_string()),
        ("PNG data written", size),
    ]
    .into_iter()
    .enumerate()
    {
        let w = WIDTH / 3.;
        let x = LEFT + i as f32 * w;
        if i > 0 {
            p.fill(Rect::new(x, 105., 1., 51.), 0., t.line);
        }
        p.text(
            Rect::new(x, 92., w, 44.),
            &value,
            strong(26).center(),
            if i == 0 { t.accent } else { t.ink },
        );
        p.text(
            Rect::new(x, 135., w, 26.),
            label,
            regular(13).center(),
            t.muted,
        );
    }

    p.text(
        Rect::new(LEFT, 192., 350., 32.),
        "Saved by capture mode",
        strong(16),
        t.ink,
    );
    for mode in Mode::ALL {
        let y = 247. + 40. * mode as usize as f32;
        let count = stats.by_mode[mode as usize];
        let fraction = (count as f32 / stats.saved.max(1) as f32).min(1.);
        icon(p, Icon::Capture(mode), (LEFT + 12., y), 18., t.muted);
        p.text(
            Rect::new(LEFT + 34., y - 14., 100., 28.),
            mode.label(),
            regular(14),
            t.ink,
        );
        p.fill(Rect::new(LEFT + 137., y - 4., 300., 8.), 4., t.raised);
        if count > 0 {
            p.fill(
                Rect::new(LEFT + 137., y - 4., (300. * fraction).max(3.), 8.),
                4.,
                t.button,
            );
        }
        p.text(
            Rect::new(LEFT + 448., y - 14., 70., 28.),
            &count.to_string(),
            strong(14).center(),
            t.ink,
        );
    }

    for (x, glyph, label, count) in [
        (
            LEFT,
            Icon::Tool(Tool::SafeBlur),
            "With safe blur",
            stats.protected,
        ),
        (LEFT + 266., Icon::Clipboard, "Copied", stats.copied),
    ] {
        p.fill(Rect::new(x, 398., 252., 51.), 9., t.card);
        icon(p, glyph, (x + 26., 423.), 20., t.accent);
        p.text(
            Rect::new(x + 45., 407., 125., 32.),
            label,
            strong(14),
            t.muted,
        );
        p.text(
            Rect::new(x + 166., 403., 80., 40.),
            &count.to_string(),
            strong(20).center(),
            t.ink,
        );
    }
    p.text(
        Rect::new(LEFT, 457., WIDTH, 35.),
        "Counts include successful saves across all folders on this PC.",
        regular(12),
        t.quiet,
    );
}
