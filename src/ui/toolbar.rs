//! Floating controls live in desktop pixels. Their size follows the display
//! under the starting pointer, independently of the unscaled capture pixels.
use super::{
    Action, Controls,
    icons::{Icon, icon},
};
use crate::{
    editor::{COLORS, Editor, Tool, WEIGHTS},
    frame::{Area, Point},
    paint::{Painter, Rect, regular, strong},
    storage::Mode,
};

const WIDTH: f32 = 646.;
const HEIGHT: f32 = 90.;

#[derive(Clone, Copy, Default)]
pub(super) struct Toolbar {
    bounds: Rect,
    position: Option<Point>,
    pub hidden: bool,
}

pub(super) struct State<'a> {
    pub editor: &'a Editor,
    pub selection: Option<Area>,
    pub select: bool,
    pub quick_region: bool,
    pub display: Area,
    pub dpi: f32,
    pub copy: bool,
}

impl Toolbar {
    pub fn visible_bounds(&self) -> Option<Rect> {
        (!self.hidden).then_some(self.bounds)
    }

    pub fn contains(&self, point: Point) -> bool {
        self.visible_bounds()
            .is_some_and(|r| r.contains((point.x as f32, point.y as f32)))
    }

    pub fn offset(&self, point: Point) -> Point {
        Point::new(
            point.x - self.bounds.x as i32,
            point.y - self.bounds.y as i32,
        )
    }

    pub fn place(&mut self, pos: Point) {
        self.position = Some(pos);
    }

    fn layout(&mut self, state: &State) -> f32 {
        let d = Rect::from(state.display);
        let s = state.dpi.min(d.w / (WIDTH + 16.)).min(d.h / (HEIGHT + 16.));
        let (w, h) = (WIDTH * s, HEIGHT * s);
        let (x, y) = if let Some(pos) = self.position {
            (pos.x as f32, pos.y as f32)
        } else {
            let top = d.y + 16. * s;
            let middle = d.center().0 - w / 2.;
            let selection = state
                .selection
                .and_then(|r| r.intersection(state.display))
                .map(Rect::from);
            // Leave room for the resize handles. A tall, narrow selection
            // can leave space beside it even if neither end is free.
            if let Some(r) = selection
                && r.y < top + h + 8. * s
                && r.right() > middle - 8. * s
                && r.x < middle + w + 8. * s
            {
                if d.bottom() - r.bottom() >= h + 10. * s {
                    (middle, (d.bottom() - h - 16. * s).max(r.bottom() + 8. * s))
                } else if d.right() - r.right() >= w + 10. * s {
                    ((d.right() - w - 16. * s).max(r.right() + 8. * s), top)
                } else if r.x - d.x >= w + 10. * s {
                    ((d.x + 16. * s).min(r.x - w - 8. * s), top)
                } else {
                    (middle, top)
                }
            } else {
                (middle, top)
            }
        };
        self.bounds = Rect::new(
            x.round().clamp(d.x, (d.right() - w).floor()),
            y.round().clamp(d.y, (d.bottom() - h).floor()),
            w,
            h,
        );
        s
    }

    pub fn draw(&mut self, p: &Painter, c: &mut Controls, state: State) {
        if self.hidden {
            return;
        }
        let s = self.layout(&state);
        let bar = self.bounds;
        let rect =
            |x: f32, y: f32, w: f32, h: f32| Rect::new(bar.x + x * s, bar.y + y * s, w * s, h * s);
        let font = |size: f32| (size * s).round().max(1.) as u8;
        let t = c.colors;
        let editor = state.editor;
        p.tint(
            rect(-3., -1., WIDTH + 6., HEIGHT + 7.),
            15. * s,
            0x000000,
            0.12,
        );
        p.tint(
            rect(-1., 0., WIDTH + 2., HEIGHT + 3.),
            13. * s,
            0x000000,
            0.24,
        );
        p.fill(bar, 12. * s, t.card);
        p.border(bar.inset(0.5), 12. * s, 1., t.line);
        let grip = rect(4., 4., 26., 46.);
        let hover = c.add(grip, Action::MoveToolbar);
        icon(
            p,
            Icon::Grip,
            grip.center(),
            18. * s,
            if hover { t.ink } else { t.quiet },
        );
        for x in [370., 462.] {
            p.fill(rect(x, 14., 1., 26.), 0., t.line);
        }
        let selected = state.selection.is_some();
        let tools = [
            (
                32.,
                92.,
                Action::Select,
                Icon::Capture(Mode::Region),
                "Select",
                state.select,
                true,
            ),
            (
                128.,
                110.,
                Action::Tool(Tool::SafeBlur),
                Icon::Tool(Tool::SafeBlur),
                "Safe blur",
                !state.select && editor.tool == Tool::SafeBlur,
                true,
            ),
            (
                242.,
                38.,
                Action::Tool(Tool::Line),
                Icon::Tool(Tool::Line),
                "",
                !state.select && editor.tool == Tool::Line,
                true,
            ),
            (
                284.,
                38.,
                Action::Tool(Tool::Rectangle),
                Icon::Tool(Tool::Rectangle),
                "",
                !state.select && editor.tool == Tool::Rectangle,
                true,
            ),
            (
                326.,
                38.,
                Action::Tool(Tool::Pen),
                Icon::Tool(Tool::Pen),
                "",
                !state.select && editor.tool == Tool::Pen,
                true,
            ),
            (
                377.,
                38.,
                Action::Undo,
                Icon::Undo,
                "",
                false,
                editor.can_undo(),
            ),
            (
                418.,
                38.,
                Action::Redo,
                Icon::Redo,
                "",
                false,
                editor.can_redo(),
            ),
            (469., 38., Action::Cancel, Icon::Close, "", false, true),
            (
                510.,
                38.,
                Action::SaveCopy,
                Icon::Clipboard,
                "",
                false,
                selected,
            ),
        ];
        for (x, w, action, glyph, label, active, enabled) in tools {
            let r = rect(x, 8., w, 38.);
            let hover = enabled && c.add(r, action);
            let fg = if !enabled {
                t.line
            } else if active {
                t.accent
            } else {
                t.ink
            };
            if active || hover {
                p.fill(r, 7. * s, if active { t.wash } else { t.raised });
            }
            icon(p, glyph, (r.x + 19. * s, r.center().1), 19. * s, fg);
            if !label.is_empty() {
                p.text(
                    rect(x + 36., 8., w - 37., 38.),
                    label,
                    strong(font(14.)),
                    fg,
                );
            }
        }
        let save = rect(554., 8., 84., 38.);
        let hover = selected && c.add(save, Action::Save);
        let fg = if selected { t.on_button } else { t.quiet };
        p.fill(
            save,
            7. * s,
            if !selected {
                t.raised
            } else if hover {
                t.button_hover
            } else {
                t.button
            },
        );
        icon(
            p,
            Icon::Check,
            (save.x + 20. * s, save.center().1),
            18. * s,
            fg,
        );
        p.text(rect(588., 8., 48., 38.), "Save", strong(font(14.)), fg);
        p.fill(rect(12., 53., WIDTH - 24., 1.), 0., t.line);

        let hint = match c.hover.or(c.focus) {
            Some(Action::Select) if state.quick_region && !selected => {
                "Select   ·   V      /      Release a new selection to save immediately"
            }
            Some(Action::Select) => {
                "Select or resize   ·   V      /      Magnifier   ·   M      /      Select all   ·   Ctrl+A"
            }
            Some(Action::Tool(Tool::SafeBlur)) => {
                "Safe blur   ·   B      /      Replaces every pixel you cover"
            }
            Some(Action::Tool(Tool::Line)) => "Line   ·   L",
            Some(Action::Tool(Tool::Rectangle)) => "Rectangle   ·   R",
            Some(Action::Tool(Tool::Pen)) => "Pen   ·   P",
            Some(Action::Cancel) => "Discard capture   ·   Esc",
            Some(Action::Save) if state.copy => "Save and copy   ·   Enter",
            Some(Action::Save) => "Save   ·   Enter or Ctrl+S",
            Some(Action::SaveCopy) => "Save and copy   ·   Ctrl+C",
            Some(Action::Undo) => "Undo   ·   Ctrl+Z",
            Some(Action::Redo) => "Redo   ·   Ctrl+Y",
            Some(Action::MoveToolbar) => "Drag to move the toolbar   ·   H to hide or show",
            _ => "",
        };
        if !state.select && editor.tool != Tool::SafeBlur {
            for (i, color) in COLORS.into_iter().enumerate() {
                let r = rect(10. + 28. * i as f32, 57., 26., 28.);
                let hover = c.add(r, Action::Color(color));
                p.dot(r.center(), 7.5 * s, color);
                p.ring(r.center(), 7.5 * s, s, t.line);
                if editor.color == color || hover {
                    p.ring(
                        r.center(),
                        10. * s,
                        1.5 * s,
                        if hover { t.accent } else { t.ink },
                    );
                }
            }
            p.fill(rect(187., 62., 1., 18.), 0., t.line);
            for (i, weight) in WEIGHTS.into_iter().enumerate() {
                let r = rect(197. + 33. * i as f32, 58., 30., 26.);
                let active = editor.weight == weight;
                let hover = c.add(r, Action::Weight(weight));
                if active || hover {
                    p.fill(r, 5. * s, if active { t.wash } else { t.raised });
                }
                p.dot(
                    r.center(),
                    f32::from(weight) * 0.55 * s,
                    if active { t.accent } else { t.ink },
                );
            }
            let default = if selected {
                "V to adjust selection    ·    Enter to save"
            } else if state.quick_region {
                "Press V and drag to save on release"
            } else {
                "Press V to select a region"
            };
            p.text(
                rect(300., 54., 336., 35.),
                if hint.is_empty() { default } else { hint },
                regular(font(12.)).center(),
                t.muted,
            );
        } else {
            let text = if !hint.is_empty() {
                hint.into()
            } else if !state.select && state.quick_region && !selected {
                "Drag over private details    ·    Press V and drag to save on release".into()
            } else if !state.select {
                "Drag over private details    ·    V to select    ·    Ctrl+Z to undo".into()
            } else if let Some(r) = state.selection {
                format!(
                    "{} × {} px     ·     Drag to move or resize     ·     Enter to save     ·     H to hide tools",
                    r.w, r.h
                )
            } else if state.quick_region {
                "Drag to save on release   ·   Hold Shift for precision   ·   M to toggle lens   ·   Esc to cancel"
                    .into()
            } else {
                "Drag to select   ·   Hold Shift for precision   ·   M to toggle lens   ·   H to hide tools   ·   Esc to cancel".into()
            };
            p.text(
                rect(8., 54., WIDTH - 16., 35.),
                &text,
                regular(font(13.)).center(),
                t.muted,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;

    #[test]
    fn stays_on_the_active_display_and_avoids_crops_when_space_permits() {
        let editor = Editor::new(Frame::from_bgra(1, 1, vec![255; 4]).unwrap());
        for (display, dpi) in [
            (Area::new(0, 0, 640, 360), 1.),
            (Area::new(1920, 330, 1280, 720), 1.25),
            (Area::new(0, 150, 1080, 1920), 1.5),
            (Area::new(1280, 0, 3840, 2160), 2.),
            (Area::new(2048, 720, 2560, 1440), 2.25),
        ] {
            let mut state = State {
                editor: &editor,
                selection: None,
                select: true,
                quick_region: false,
                display,
                dpi,
                copy: false,
            };
            let mut toolbar = Toolbar::default();
            let check = |r: Rect| {
                assert!(r.x >= display.x as f32 && r.y >= display.y as f32);
                assert!(
                    r.right() <= display.right() as f32 && r.bottom() <= display.bottom() as f32
                );
            };
            toolbar.layout(&state);
            check(toolbar.bounds);
            assert!(toolbar.bounds.bottom() < (display.y + display.h / 2) as f32);
            state.selection = Some(Area::new(display.x, display.y, display.w, display.h / 2));
            toolbar.layout(&state);
            check(toolbar.bounds);
            assert!(toolbar.bounds.y > (display.y + display.h / 2) as f32);
            if (display.w / 2 - 100) as f32 > (WIDTH + 10.) * dpi {
                let slim = Area::new(display.x + display.w / 2 - 100, display.y, 200, display.h);
                state.selection = Some(slim);
                toolbar.layout(&state);
                check(toolbar.bounds);
                assert!(
                    toolbar.bounds.right() < slim.x as f32
                        || toolbar.bounds.x > slim.right() as f32
                );
            }
            for at in [Point::new(-500, -600), Point::new(9900, 9900)] {
                toolbar.place(at);
                toolbar.layout(&state);
                check(toolbar.bounds);
            }
        }
    }
}
