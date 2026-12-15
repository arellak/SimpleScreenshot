use super::{
    Action, Controls, Palette,
    icons::{Icon, icon},
};
use crate::{
    paint::{Painter, Rect, regular, strong},
    shortcuts::{MODIFIERS, Recording, Shortcut, Shortcuts, modifier_names},
};

pub(super) struct Keycaps {
    keys: Vec<(String, f32)>,
    pub width: f32,
    size: u8,
}

impl Keycaps {
    pub fn new(p: &Painter, binding: Option<Shortcut>, size: u8, limit: f32) -> Self {
        Self::from_parts(
            p,
            binding.map(Shortcut::parts).unwrap_or_default(),
            size,
            limit,
        )
    }

    fn from_parts(p: &Painter, parts: Vec<String>, size: u8, limit: f32) -> Self {
        let mut keys = Vec::new();
        let mut width = 0.;
        let mut font = size;
        while font >= 10 {
            keys.clear();
            width = 0.;
            for part in &parts {
                let w = (p.text_width(part, strong(font)) + 14.).max(f32::from(font) * 2.);
                if width != 0. {
                    width += 5.;
                }
                width += w;
                keys.push((part.clone(), w));
            }
            if width <= limit || font == 10 {
                break;
            }
            font -= 1;
        }
        if width > limit {
            // A localized key name can be long. Preserve the modifiers.
            if let Some((_, last)) = keys.last_mut() {
                *last = (*last - (width - limit)).max(18.);
            }
            width = limit;
        }
        if keys.is_empty() {
            width = 98.;
        }
        Self {
            keys,
            width,
            size: font,
        }
    }

    pub fn draw(&self, p: &Painter, t: Palette, r: Rect, featured: bool, conflict: bool) {
        let (bg, line, fg) = if featured {
            (0xffdf99, 0xd19934, 0x443213)
        } else {
            (t.raised, t.line, t.ink)
        };
        let alert = if featured { 0x93251f } else { t.warning };
        if self.keys.is_empty() {
            p.text(
                r,
                "Set shortcut",
                strong(13).center(),
                if featured { fg } else { t.accent },
            );
            return;
        }
        let h = (f32::from(self.size) * 2. + 2.).max(25.);
        let mut x = r.center().0 - self.width / 2.;
        for (text, w) in &self.keys {
            let key = Rect::new(x, r.center().1 - h / 2., *w, h);
            p.fill(key, 5., bg);
            p.border(key.inset(0.5), 5., 1., if conflict { alert } else { line });
            p.text(
                key,
                text,
                strong(self.size).center(),
                if conflict { alert } else { fg },
            );
            x += w + 5.;
        }
    }
}

pub(super) fn recorder(p: &Painter, c: &mut Controls, r: &Recording, bindings: Shortcuts) {
    let t = c.colors;
    let box_rect = Rect::new(115., 69., 510., 366.);
    p.fill(box_rect, 16., t.card);
    p.border(box_rect.inset(0.5), 16., 1., t.line);
    icon(p, Icon::Key, (154., 110.), 24., t.accent);
    p.text(
        Rect::new(178., 90., 392., 38.),
        &format!("{} shortcut", r.mode.label()),
        strong(21),
        t.ink,
    );
    let current = bindings
        .get(r.mode)
        .map(Shortcut::label)
        .unwrap_or_else(|| "Off".into());
    p.text(
        Rect::new(142., 135., 455., 24.),
        &format!("Current shortcut    ·    {current}"),
        regular(13),
        t.muted,
    );
    let field = Rect::new(142., 174., 456., 68.);
    p.fill(field, 9., t.rail);
    p.border(
        field.inset(0.75),
        9.,
        1.5,
        if r.error.is_empty() {
            t.accent
        } else {
            t.warning
        },
    );
    let parts = r
        .candidate
        .map(Shortcut::parts)
        .unwrap_or_else(|| modifier_names(r.modifiers()));
    if parts.is_empty() {
        p.text(field, "Press a shortcut", strong(17).center(), t.ink);
    } else {
        Keycaps::from_parts(p, parts, 17, 430.).draw(p, t, field, false, false);
    }

    let mods = r.preview_modifiers();
    for (i, (mask, label)) in MODIFIERS.into_iter().enumerate() {
        let toggle = Rect::new(142. + i as f32 * 80., 255., 73., 35.);
        let active = mods & mask != 0;
        let hover = c.add(toggle, Action::ToggleModifier(mask));
        let fg = if active || hover { t.accent } else { t.ink };
        p.fill(toggle, 7., if active { t.wash } else { t.raised });
        p.border(
            toggle.inset(0.5),
            7.,
            1.,
            if active || hover { t.accent } else { t.line },
        );
        p.text(toggle, label, strong(13).center(), fg);
    }
    let pick = Rect::new(467., 255., 131., 35.);
    let hover = c.add(pick, Action::PickKey);
    p.fill(pick, 7., if hover { t.wash } else { t.raised });
    p.border(
        pick.inset(0.5),
        7.,
        1.,
        if hover { t.accent } else { t.line },
    );
    p.text(
        Rect::new(475., 255., 95., 35.),
        "Choose key",
        strong(13).center(),
        t.ink,
    );
    icon(p, Icon::Down, (579., 272.), 15., t.muted);

    let warning = if !r.error.is_empty() {
        Some(r.error.clone())
    } else if let Some(other) = r.candidate.and_then(|key| bindings.conflict(r.mode, key)) {
        Some(format!(
            "Already assigned to {}. Choose another key.",
            other.label()
        ))
    } else if r.candidate.is_some_and(|s| s.modifiers == 0) {
        Some("This key will start a capture even when typing in other apps.".into())
    } else {
        None
    };
    p.text(
        Rect::new(142., 298., 456., 34.),
        warning
            .as_deref()
            .unwrap_or("Type a combination or use the buttons. Esc cancels."),
        regular(13),
        if warning.is_some() {
            t.warning
        } else {
            t.muted
        },
    );
    p.fill(Rect::new(142., 350., 456., 1.), 0., t.line);
    for (x, w, label, action) in [
        (140., 61., "Clear", Action::ClearShortcut),
        (209., 113., "Use default", Action::DefaultShortcut),
    ] {
        let rect = Rect::new(x, 372., w, 37.);
        let hover = c.add(rect, action);
        if hover {
            p.fill(rect, 7., t.raised);
        }
        p.text(
            rect,
            label,
            strong(13).center(),
            if hover { t.accent } else { t.muted },
        );
    }
    c.button(
        p,
        Rect::new(400., 372., 88., 37.),
        Action::Cancel,
        "Cancel",
        false,
    );
    let apply = Rect::new(498., 372., 100., 37.);
    if r.candidate.is_some() {
        c.button(p, apply, Action::ApplyShortcut, "Apply", true);
    } else {
        p.fill(apply, 7., t.raised);
        p.text(apply, "Apply", strong(13).center(), t.quiet);
    }
}
