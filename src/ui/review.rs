use super::{
    Action, Controls, WHITE,
    icons::{Icon, icon},
};
use crate::{
    editor::{COLORS, Editor, Tool, WEIGHTS},
    frame::{Frame, Point},
    paint::{Painter, Pos, Rect, regular, strong},
    storage::{Mode, Theme},
};
use anyhow::Result;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

#[derive(Default)]
struct View {
    canvas: Rect,
    image: Rect,
    scale: f32,
    zoom: f32,
    pan: Pos,
}

impl View {
    fn layout(&mut self, frame: &Frame, canvas: Rect, dpi: f32) {
        self.canvas = canvas;
        let (w, h) = (frame.width() as f32, frame.height() as f32);
        let limit = if w.max(h) < 280. { 4. } else { 1. };
        let fit = ((canvas.w - 40.) / w)
            .min((canvas.h - 40.) / h)
            .min(limit / dpi)
            .max(0.001);
        self.scale = fit * self.zoom;
        let (w, h) = (w * self.scale, h * self.scale);
        let clamp = |amount: f32, size: f32, space: f32| {
            let max = ((size - space) / 2. + 20.).max(0.);
            amount.clamp(-max, max)
        };
        self.pan = (
            clamp(self.pan.0, w, canvas.w),
            clamp(self.pan.1, h, canvas.h),
        );
        let snap = |value: f32| (value * dpi).round() / dpi;
        self.image = Rect::new(
            snap(canvas.center().0 - w / 2. + self.pan.0),
            snap(canvas.center().1 - h / 2. + self.pan.1),
            w,
            h,
        );
    }

    fn pixel(&self, pos: Pos) -> Point {
        Point::new(
            ((pos.0 - self.image.x) / self.scale).floor() as i32,
            ((pos.1 - self.image.y) / self.scale).floor() as i32,
        )
    }

    fn over_image(&self, pos: Pos) -> bool {
        self.canvas.contains(pos) && self.image.contains(pos)
    }

    fn zoom(&mut self, steps: i8, pos: Option<Pos>) {
        let factor = if steps == 0 {
            1.
        } else {
            (self.zoom * 1.25_f32.powi(steps.into())).clamp(1., 64.)
        };
        let center = self.canvas.center();
        let anchor = pos.filter(|&pt| self.over_image(pt)).unwrap_or(center);
        let move_axis = |p: f32, a: f32, c: f32| a - c + (p + c - a) * factor / self.zoom;
        self.pan = if factor == 1. {
            (0., 0.)
        } else {
            (
                move_axis(self.pan.0, anchor.0, center.0),
                move_axis(self.pan.1, anchor.1, center.1),
            )
        };
        self.zoom = factor;
    }
}

pub struct Review {
    pub mode: Mode,
    pub editor: Editor,
    view: View,
    dragging: Option<Pos>,
    bitmap: Option<ID2D1Bitmap>,
}

impl Review {
    pub fn new(mode: Mode, frame: Frame) -> Self {
        Self::from_editor(mode, Editor::new(frame))
    }

    pub fn from_editor(mode: Mode, editor: Editor) -> Self {
        Self {
            mode,
            editor,
            view: View {
                zoom: 1.,
                ..View::default()
            },
            dragging: None,
            bitmap: None,
        }
    }

    pub fn over_image(&self, pos: Pos) -> bool {
        self.view.over_image(pos)
    }

    pub fn begin(&mut self, pos: Pos, pan: bool) -> bool {
        if !self.view.over_image(pos) {
            return false;
        }
        if pan {
            self.dragging = Some(pos);
        } else {
            let pad = (1. / self.view.scale).ceil() as i32;
            self.editor.begin(self.view.pixel(pos), pad);
        }
        true
    }

    pub fn motion(&mut self, pos: Pos) -> bool {
        if let Some(last) = self.dragging {
            self.view.pan.0 += pos.0 - last.0;
            self.view.pan.1 += pos.1 - last.1;
            self.dragging = Some(pos);
        } else if self.editor.is_drawing() {
            self.editor.extend(self.view.pixel(pos));
        } else {
            return false;
        }
        true
    }

    pub fn end(&mut self) {
        self.dragging = None;
        self.editor.commit();
    }

    pub fn zoom(&mut self, steps: i8, at: Option<Pos>) {
        if self.dragging.is_none() && !self.editor.is_drawing() {
            self.view.zoom(steps, at);
        }
    }

    pub fn action(&mut self, action: Action) {
        match action {
            Action::Fit => self.zoom(0, None),
            Action::Zoom(step) => self.zoom(step, None),
            _ => self.editor.ui_action(action),
        }
    }

    pub fn draw(
        &mut self,
        p: &Painter,
        controls: &mut Controls,
        bounds: Rect,
        dpi: f32,
        copy: bool,
        theme: Theme,
    ) -> Result<()> {
        controls.start(theme);
        p.clear(controls.colors.card);
        self.toolbar(p, controls, bounds.w, copy);
        self.options(p, controls, bounds.w);
        let canvas = Rect::new(0., 104., bounds.w, (bounds.h - 146.).max(1.));
        p.fill(canvas, 0., controls.colors.canvas);

        let changed = self.editor.take_changes();
        let frame = self.editor.image();
        self.view.layout(frame, canvas, dpi);
        if let Some(bitmap) = &self.bitmap {
            if let Some(area) = changed {
                p.update_bitmap(bitmap, frame, area)?;
            }
        } else {
            self.bitmap = Some(p.bitmap(frame)?);
        }
        let image = self.view.image;
        let ratio = self.view.scale * dpi;
        p.clipped(canvas, || {
            p.border(image.inset(-1.), 0., 2., controls.colors.line);
            if let Some(bitmap) = &self.bitmap {
                p.draw_bitmap(bitmap, image, ratio >= 1.);
            }
        });
        self.status(p, controls, bounds, ratio);
        controls.finish(p);
        Ok(())
    }

    fn toolbar(&self, p: &Painter, c: &mut Controls, w: f32, copy: bool) {
        let t = c.colors;
        let compact = w < 760.;
        let mut x = 14.;
        for (i, tool) in Tool::ALL.into_iter().enumerate() {
            let width = if compact {
                42.
            } else {
                [117., 83., 117., 76.][i]
            };
            let r = Rect::new(x, 11., width, 36.);
            let active = self.editor.tool == tool;
            let hover = c.add(r, Action::Tool(tool));
            if active || hover {
                p.fill(r, 7., if active { t.wash } else { t.raised });
            }
            let fg = if active { t.accent } else { t.ink };
            icon(p, Icon::Tool(tool), (x + 21., 29.), 19., fg);
            if !compact {
                p.text(
                    Rect::new(x + 38., 11., width - 39., 36.),
                    tool.label(),
                    strong(14),
                    fg,
                );
            }
            x += width + 2.;
        }
        x += 8.;
        p.line((x, 17.), (x, 41.), 1., t.line);
        x += 8.;
        for (action, symbol, available) in [
            (Action::Undo, Icon::Undo, self.editor.can_undo()),
            (Action::Redo, Icon::Redo, self.editor.can_redo()),
        ] {
            let r = Rect::new(x, 11., 36., 36.);
            if available && c.add(r, action) {
                p.fill(r, 7., t.raised);
            }
            icon(
                p,
                symbol,
                r.center(),
                20.,
                if available { t.ink } else { t.line },
            );
            x += 39.;
        }
        let save_width = if copy { 118. } else { 91. };
        let save = Rect::new(w - save_width - 15., 11., save_width, 36.);
        c.button(
            p,
            Rect::new(save.x - 86., 11., 76., 36.),
            Action::Cancel,
            "Cancel",
            false,
        );
        c.button(
            p,
            save,
            Action::Save,
            if copy { "Save & copy" } else { "Save  ↵" },
            true,
        );
    }

    fn options(&self, p: &Painter, c: &mut Controls, w: f32) {
        let t = c.colors;
        p.fill(Rect::new(0., 58., w, 46.), 0., t.raised);
        p.line((0., 58.5), (w, 58.5), 1., t.line);
        if self.editor.tool == Tool::SafeBlur {
            p.dot((28., 81.), 8., t.button);
            icon(p, Icon::Check, (28., 81.), 14., t.on_button);
            p.text(
                Rect::new(46., 58., w - 56., 46.),
                "Drag over private details. Safe blur replaces every covered pixel.",
                regular(13),
                t.accent,
            );
            return;
        }
        p.text(Rect::new(21., 58., 48., 46.), "Color", strong(13), t.ink);
        for (i, color) in COLORS.into_iter().enumerate() {
            let r = Rect::new(69. + i as f32 * 32., 66., 30., 30.);
            let hover = c.add(r, Action::Color(color));
            if self.editor.color == color || hover {
                p.ring(r.center(), 12., 2., if hover { t.accent } else { t.ink });
            }
            p.dot(r.center(), 8.5, color);
            if color == WHITE {
                p.ring(r.center(), 8.5, 1., t.line);
            }
        }
        p.line((279., 70.), (279., 92.), 1., t.line);
        p.text(Rect::new(300., 58., 53., 46.), "Width", strong(13), t.ink);
        for (i, weight) in WEIGHTS.into_iter().enumerate() {
            let r = Rect::new(354. + i as f32 * 41., 66., 38., 30.);
            let hover = c.add(r, Action::Weight(weight));
            if self.editor.weight == weight || hover {
                p.fill(
                    r,
                    6.,
                    if self.editor.weight == weight {
                        t.wash
                    } else {
                        t.card
                    },
                );
                p.border(
                    r.inset(0.5),
                    6.,
                    1.,
                    if self.editor.weight == weight {
                        t.accent
                    } else {
                        t.line
                    },
                );
            }
            p.line(
                (r.x + 9., 81.),
                (r.right() - 9., 81.),
                weight as f32,
                t.accent,
            );
        }
    }

    fn status(&self, p: &Painter, c: &mut Controls, bounds: Rect, ratio: f32) {
        let t = c.colors;
        let y = bounds.bottom() - 42.;
        let frame = self.editor.image();
        p.text(
            Rect::new(18., y, 190., 42.),
            &format!("{} × {} px", frame.width(), frame.height()),
            strong(13),
            t.ink,
        );
        let hint = match c.hover {
            Some(Action::Tool(Tool::SafeBlur)) => "Safe blur   B",
            Some(Action::Tool(Tool::Line)) => "Line   L",
            Some(Action::Tool(Tool::Pen)) => "Pen   P",
            Some(Action::Tool(Tool::Rectangle)) => "Rectangle   R",
            Some(Action::Cancel) => "Discard capture   Esc",
            Some(Action::Save) => "Save   Enter   •   Save and copy   Ctrl+C",
            Some(Action::Undo) => "Undo   Ctrl+Z",
            Some(Action::Redo) => "Redo   Ctrl+Y",
            Some(Action::Fit) => "Fit to window   0",
            _ if bounds.w < 700. => "Scroll to zoom",
            _ => "Scroll to zoom    ·    Space + drag to pan",
        };
        p.text(
            Rect::new(150., y, bounds.w - 310., 42.),
            hint,
            regular(12).center(),
            t.muted,
        );
        let x = bounds.right() - 149.;
        for (action, symbol, offset) in [
            (Action::Zoom(-1), Icon::Minus, 0.),
            (Action::Zoom(1), Icon::Plus, 104.),
        ] {
            let r = Rect::new(x + offset, y + 6., 32., 30.);
            if c.add(r, action) {
                p.fill(r, 6., t.wash);
            }
            icon(p, symbol, r.center(), 19., t.ink);
        }
        let fit = Rect::new(x + 34., y + 6., 68., 30.);
        if c.add(fit, Action::Fit) {
            p.fill(fit, 6., t.wash);
        }
        p.text(
            fit,
            &format!("{:.0}%", 100. * ratio),
            strong(13).center(),
            t.accent,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_anchored_zoom_preserves_pixel_and_fit_resets_pan() {
        let frame = Frame::from_bgra(1000, 500, vec![255; 1000 * 500 * 4]).unwrap();
        let canvas = Rect::new(0., 100., 540., 290.);
        let mut view = View {
            zoom: 1.,
            ..Default::default()
        };
        view.layout(&frame, canvas, 1.5);
        let pos = (170., 180.);
        let before = view.pixel(pos);
        assert_eq!(before, Point::new(300, 120));
        view.zoom(4, Some(pos));
        view.layout(&frame, canvas, 1.5);
        let after = view.pixel(pos);
        assert!((before.x - after.x).abs() <= 1 && (before.y - after.y).abs() <= 1);
        view.zoom(0, None);
        view.layout(&frame, canvas, 1.5);
        assert_eq!(before, view.pixel(pos));
        assert_eq!(view.pan, (0., 0.));
    }
}
