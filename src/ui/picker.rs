mod lens;

use super::{Action, Controls, GOLD, WHITE, toolbar::Toolbar};
use crate::{
    desktop::{self, WindowTarget},
    editor::Editor,
    frame::{Area, Frame, Point},
    native,
    paint::{Painter, Rect, strong},
    storage::{Mode, Theme},
};
use anyhow::Result;
use windows::{
    Win32::{Graphics::Direct2D::ID2D1Bitmap, UI::WindowsAndMessaging::*},
    core::PCWSTR,
};

// All gestures are relative to the original press, never the previous mouse
// message. A clipped drag can return to its starting point without drift.
#[derive(Clone, Copy)]
enum Drag {
    Crop {
        start: Point,
        previous: Option<Area>,
    },
    Adjust {
        start: Point,
        crop: Area,
        x: i32,
        y: i32,
    },
    Mark,
    Window,
    Toolbar {
        offset: Point,
        previous: Toolbar,
    },
}

fn adjust_axis(start: i32, size: i32, delta: i32, edge: i32, limit: i32) -> (i32, i32) {
    let end = start + size;
    match edge {
        -1 => {
            let x = (start + delta).clamp(0, end - 1);
            (x, end - x)
        }
        1 => (start, (size + delta).clamp(1, limit - start)),
        _ => ((start + delta).clamp(0, limit - size), size),
    }
}

pub struct Picker {
    pub mode: Mode,
    bounds: Area,
    editor: Editor,
    bitmap: Option<ID2D1Bitmap>,
    windows: Vec<WindowTarget>,
    point: Point,
    crop: Option<Area>,
    select: bool,
    show_lens: bool,
    // While Shift is held, each axis retains its unused quarter-pixels.
    precision: Option<Point>,
    quick_region: bool,
    drag: Option<Drag>,
    toolbar: Toolbar,
    display: Area,
    dpi: f32,
}

impl Picker {
    pub fn new(
        mode: Mode,
        bounds: Area,
        frame: Frame,
        windows: Vec<WindowTarget>,
        cursor: Point,
        quick_region: bool,
    ) -> Self {
        let mut picker = Self {
            mode,
            bounds,
            editor: Editor::new(frame),
            windows,
            bitmap: None,
            point: bounds.local(bounds.clamp(cursor)),
            crop: None,
            select: true,
            show_lens: true,
            precision: None,
            quick_region,
            drag: None,
            toolbar: Toolbar::default(),
            display: Area::default(),
            dpi: 1.,
        };
        picker.set_display();
        picker
    }

    fn cursor_display(&self) -> (Area, f32) {
        if self.display.contains(self.point) {
            return (self.display, self.dpi);
        }
        let absolute = Point::new(self.bounds.x + self.point.x, self.bounds.y + self.point.y);
        let display = desktop::monitor(absolute)
            .ok()
            .and_then(|m| Area::from(m.rcMonitor).intersection(self.bounds))
            .unwrap_or(self.bounds)
            .translated(-self.bounds.x, -self.bounds.y);
        (display, native::monitor_scale(absolute))
    }

    fn set_display(&mut self) {
        (self.display, self.dpi) = self.cursor_display();
    }

    pub fn target(&self) -> Option<&WindowTarget> {
        let absolute = Point::new(self.point.x + self.bounds.x, self.point.y + self.bounds.y);
        self.windows
            .iter()
            .find(|win| win.bounds.contains(absolute))
    }

    pub fn selection(&self) -> Option<Area> {
        if self.mode == Mode::Window {
            self.target()?
                .bounds
                .intersection(self.bounds)
                .map(|r| r.translated(-self.bounds.x, -self.bounds.y))
        } else {
            self.crop
        }
    }

    pub fn export(&self) -> Result<Option<Editor>> {
        // Never silently substitute the whole desktop for a missing selection.
        self.crop.map(|r| self.editor.cropped(r)).transpose()
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn toggle_lens(&mut self) {
        self.show_lens = !self.show_lens;
        self.precision = None;
    }

    pub fn set_precision(&mut self, shift: bool) -> bool {
        let enabled = shift && self.lens_visible();
        if self.precision.is_some() == enabled {
            return false;
        }
        self.precision = enabled.then_some(Point::default());
        true
    }

    /// The OS pointer is placed at the result after each move. Its resulting
    /// zero-delta mouse message must leave the fractional motion intact.
    pub fn pointer_motion(&mut self, input: Point) -> Point {
        let Some(carry) = &mut self.precision else {
            return input;
        };
        let step = |at: i32, to: i32, remainder: &mut i32| {
            let delta = to - at + *remainder;
            *remainder = delta % 4;
            at + delta / 4
        };
        Point::new(
            step(self.point.x, input.x, &mut carry.x),
            step(self.point.y, input.y, &mut carry.y),
        )
    }

    // A queued button message can still refer to the unadjusted mouse
    // position. Click and release on the pixel shown by the magnifier.
    pub fn pointer_position(&self, input: Point) -> Point {
        if self.precision.is_some() {
            self.point
        } else {
            input
        }
    }

    pub fn action(&mut self, action: Action) {
        if self.mode != Mode::Region || self.dragging() {
            return;
        }
        match action {
            Action::Select => self.select = true,
            Action::Tool(_) => {
                self.select = false;
                self.precision = None;
                self.editor.ui_action(action);
            }
            Action::SelectAll => {
                self.crop = Some(self.editor.image().bounds());
                self.select = true;
            }
            Action::ClearSelection => {
                self.crop = None;
                self.select = true;
            }
            Action::ToggleToolbar => {
                self.toolbar.hidden = !self.toolbar.hidden;
                if !self.toolbar.hidden {
                    self.set_display();
                }
            }
            _ => self.editor.ui_action(action),
        }
    }

    pub fn nudge(&mut self, dx: i32, dy: i32) {
        if !self.dragging()
            && let Some(r) = &mut self.crop
        {
            let image = self.editor.image().bounds();
            r.x = (r.x + dx).clamp(0, image.w - r.w);
            r.y = (r.y + dy).clamp(0, image.h - r.h);
        }
    }

    fn edges(&self, point: Point) -> Option<(i32, i32)> {
        let r = self.crop?;
        let pad = (6. * self.dpi) as i32;
        let edge = |pos: i32, start: i32, len: i32| {
            let d1 = pos - start;
            let d2 = start + len - 1 - pos;
            if d1.min(d2) < -pad {
                return None;
            }
            // Keep the center of small regions available for moving.
            let tolerance = pad.min(len / 4);
            Some(if d1.min(d2) > tolerance {
                0
            } else if d1 < d2 {
                -1
            } else {
                1
            })
        };
        Some((edge(point.x, r.x, r.w)?, edge(point.y, r.y, r.h)?))
    }

    pub fn cursor(&self, point: Point) -> PCWSTR {
        if self.mode == Mode::Window {
            return IDC_HAND;
        }
        if matches!(self.drag, Some(Drag::Toolbar { .. })) {
            return IDC_SIZEALL;
        }
        let edges = match self.drag {
            Some(Drag::Adjust { x, y, .. }) => Some((x, y)),
            None if self.select => self.edges(point),
            _ => None,
        };
        match edges {
            Some((0, 0)) => IDC_SIZEALL,
            Some((0, _)) => IDC_SIZENS,
            Some((_, 0)) => IDC_SIZEWE,
            Some((x, y)) if x == y => IDC_SIZENWSE,
            Some(_) => IDC_SIZENESW,
            None => IDC_CROSS,
        }
    }

    pub fn begin(&mut self, point: Point, grip: bool) -> bool {
        if self.dragging() {
            return false;
        }
        self.point = self.editor.image().bounds().clamp(point);
        let start = self.point;
        self.set_display();
        if let Some(carry) = &mut self.precision {
            *carry = Point::default();
        }
        self.drag = Some(if self.mode == Mode::Window {
            if self.target().is_none() {
                return false;
            }
            Drag::Window
        } else if grip {
            self.precision = None;
            Drag::Toolbar {
                offset: self.toolbar.offset(start),
                previous: self.toolbar,
            }
        } else if self.toolbar.contains(start) {
            return false;
        } else if !self.select {
            self.editor.begin(start, 2);
            Drag::Mark
        } else if let Some((x, y)) = self.edges(start) {
            Drag::Adjust {
                start,
                crop: self.crop.unwrap(),
                x,
                y,
            }
        } else {
            let previous = self.crop.replace(Area::from_pixels(start, start));
            Drag::Crop { start, previous }
        });
        true
    }

    pub fn move_to(&mut self, pos: Point) -> bool {
        let image = self.editor.image().bounds();
        let point = image.clamp(pos);
        if point == self.point {
            return false;
        }
        self.point = point;
        if self.dragging() || self.mode == Mode::Window {
            self.set_display();
        }
        match self.drag {
            Some(Drag::Crop { start, .. }) => self.crop = Some(Area::from_pixels(start, point)),
            Some(Drag::Adjust { start, crop, x, y }) => {
                let movement = (x, y) == (0, 0);
                let dx = if x != 0 || movement {
                    point.x - start.x
                } else {
                    0
                };
                let dy = if y != 0 || movement {
                    point.y - start.y
                } else {
                    0
                };
                let (x, w) = adjust_axis(crop.x, crop.w, dx, x, image.w);
                let (y, h) = adjust_axis(crop.y, crop.h, dy, y, image.h);
                self.crop = Some(Area::new(x, y, w, h));
            }
            Some(Drag::Mark) => self.editor.extend(point),
            Some(Drag::Toolbar { offset, .. }) => {
                self.toolbar
                    .place(Point::new(point.x - offset.x, point.y - offset.y));
            }
            _ if self.mode == Mode::Window => {}
            _ => return self.select && (self.crop.is_none() || self.show_lens),
        }
        true
    }

    /// Only a new region or window selection can trigger a save on release.
    /// Drawing, toolbar drags and crop adjustments never implicitly save.
    pub fn end(&mut self, point: Point) -> bool {
        self.move_to(point);
        match self.drag.take() {
            Some(Drag::Mark) => self.editor.commit(),
            Some(Drag::Crop { start, previous }) if self.point == start => self.crop = previous,
            Some(Drag::Crop { .. }) => return self.quick_region,
            Some(Drag::Window) => return self.target().is_some(),
            _ => {}
        }
        false
    }

    pub fn cancel_drag(&mut self) -> bool {
        self.precision = None;
        match self.drag.take() {
            Some(Drag::Crop { previous, .. }) => self.crop = previous,
            Some(Drag::Adjust { crop, .. }) => self.crop = Some(crop),
            Some(Drag::Mark) => self.editor.cancel_mark(),
            Some(Drag::Toolbar { previous, .. }) => self.toolbar = previous,
            Some(_) => {}
            None => return false,
        }
        true
    }

    pub fn draw(
        &mut self,
        p: &Painter,
        c: &mut Controls,
        screen: Rect,
        theme: Theme,
        copy: bool,
    ) -> Result<()> {
        c.start(theme);
        let change = self.editor.take_changes();
        let image = self.editor.image();
        if let Some(bitmap) = &self.bitmap {
            if let Some(area) = change {
                p.update_bitmap(bitmap, image, area)?;
            }
        } else {
            self.bitmap = Some(p.bitmap(image)?);
        }
        let bitmap = self.bitmap.as_ref().unwrap();
        p.draw_bitmap(bitmap, screen, true);
        let area = self.selection();
        let dim = |r| p.tint(r, 0., 0x090b16, 0.20);
        if let Some(area) = area {
            let r = Rect::from(area);
            dim(Rect::new(0., 0., screen.w, r.y));
            dim(Rect::new(0., r.bottom(), screen.w, screen.h - r.bottom()));
            dim(Rect::new(0., r.y, r.x, r.h));
            dim(Rect::new(r.right(), r.y, screen.w - r.right(), r.h));
            p.border(r.inset(-1.5), 0., 3., 0x282331);
            p.border(r.inset(-1.), 0., 2., GOLD);
            if self.mode == Mode::Region && self.select && !self.dragging() {
                let half = 4. * self.dpi;
                for x in [r.x, r.center().0, r.right()] {
                    for y in [r.y, r.center().1, r.bottom()] {
                        if (x, y) != r.center() {
                            let grip = Rect::new(x - half, y - half, half * 2., half * 2.);
                            p.fill(grip, 2., GOLD);
                            p.border(grip, 2., 1., 0x282331);
                        }
                    }
                }
            }
        } else if self.select {
            dim(screen);
        }
        if self.mode == Mode::Window {
            let text = self
                .target()
                .map(|w| format!("Click to capture   ·   {}", w.title))
                .unwrap_or_else(|| "Point to a window   ·   Esc cancels".into());
            self.hint(p, &text, 360.);
        } else {
            if self.select && self.crop.is_none() && !self.dragging() {
                p.tint(
                    Rect::new(self.point.x as f32, 0., 1., screen.h),
                    0.,
                    WHITE,
                    0.54,
                );
                p.tint(
                    Rect::new(0., self.point.y as f32, screen.w, 1.),
                    0.,
                    WHITE,
                    0.54,
                );
            }
            if matches!(self.drag, None | Some(Drag::Toolbar { .. })) {
                self.toolbar.draw(
                    p,
                    c,
                    super::toolbar::State {
                        editor: &self.editor,
                        display: self.display,
                        dpi: self.dpi,
                        selection: self.crop,
                        select: self.select,
                        quick_region: self.quick_region,
                        copy,
                    },
                );
            }
            if self.select {
                self.draw_lens(p, bitmap, theme);
            }
        }
        c.finish(p);
        Ok(())
    }

    fn hint(&self, p: &Painter, text: &str, width: f32) {
        let (x, y) = (self.point.x as f32, self.point.y as f32);
        let display = Rect::from(self.display);
        let dpi = self.dpi;
        let (w, h) = ((width * dpi).min(display.w), 32. * dpi);
        let left = if x + w + 30. * dpi > display.right() {
            x - w - 20. * dpi
        } else {
            x + 20. * dpi
        };
        let top = if y + h + 35. * dpi > display.bottom() {
            y - h - 18. * dpi
        } else {
            y + 24. * dpi
        };
        let hint = Rect::new(left.max(display.x), top.max(display.y), w, h);
        p.fill(hint, 7. * dpi, 0x1b1b22);
        p.text(
            hint.inset(4. * dpi),
            text,
            strong((13. * dpi).round() as u8).center(),
            WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_keeps_the_background_legible_and_the_selection_untinted() -> Result<()> {
        let frame = Frame::from_bgra(800, 520, vec![200; 800 * 520 * 4])?;
        let bounds = frame.bounds();
        let painter = Painter::new()?;
        let surface = desktop::Surface::new(800, 520)?;
        for mode in [Mode::Region, Mode::Window] {
            let mut picker = Picker::new(
                mode,
                bounds,
                frame.clone(),
                vec![WindowTarget {
                    handle: 1,
                    process: 1,
                    title: "Test".into(),
                    bounds: Area::new(100, 150, 500, 300),
                }],
                Point::new(150, 180),
                false,
            );
            if mode == Mode::Region {
                drag(&mut picker, (100, 150), (599, 449));
            }
            painter.paint(surface.dc, bounds, 1., |p, r| {
                picker.draw(p, &mut Controls::default(), r, Theme::Dark, false)
            })?;
            let preview = surface.frame()?;
            let outside = preview.crop(Area::new(10, 500, 1, 1))?.rgb();
            assert!(
                outside.iter().all(|c| (145..=180).contains(c)),
                "{mode:?} outside {outside:?}"
            );
            assert_eq!(preview.crop(Area::new(120, 420, 1, 1))?.rgb(), [200; 3]);
        }
        Ok(())
    }

    #[test]
    fn region_magnifies_the_cursor_pixel_without_tint_or_smoothing() -> Result<()> {
        let mut frame = Frame::from_bgra(800, 520, vec![200; 800 * 520 * 4])?;
        let bounds = frame.bounds();
        let marker = [12, 173, 61, 255];
        let index = (220 * 800 + 372) * 4;
        frame.pixels_mut()[index..index + 4].copy_from_slice(&marker);
        let mut picker = Picker::new(
            Mode::Region,
            bounds,
            frame.clone(),
            vec![],
            Point::new(372, 220),
            false,
        );
        picker.display = bounds;
        picker.dpi = 1.;
        let p = Painter::new()?;
        let surface = desktop::Surface::new(800, 520)?;
        let paint = |picker: &mut Picker| -> Result<Frame> {
            p.paint(surface.dc, bounds, 1., |p, r| {
                picker.draw(p, &mut Controls::default(), r, Theme::Dark, false)
            })?;
            surface.frame()
        };
        let preview = paint(&mut picker)?;
        let count = |f: &Frame| {
            f.pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| **pixel == marker)
                .count()
        };
        assert!(
            count(&preview) >= 16,
            "Expected a block of the exact source color"
        );
        assert_eq!(count(&preview.crop(Area::new(360, 208, 25, 25))?), 0);
        assert!(picker.begin(Point::new(90, 160), false));
        assert!(picker.move_to(Point::new(372, 220)));
        assert!(count(&paint(&mut picker)?) >= 16);
        picker.end(Point::new(372, 220));
        assert!(picker.move_to(Point::new(375, 221)));
        picker.action(Action::SelectAll);
        assert!(count(&paint(&mut picker)?) >= 16);
        assert!(picker.export()?.unwrap().image().pixels() == frame.pixels());
        picker.toggle_lens();
        assert_eq!(count(&paint(&mut picker)?), 1);
        picker.toggle_lens();
        picker.action(Action::Tool(crate::editor::Tool::SafeBlur));
        assert_eq!(count(&paint(&mut picker)?), 1);
        drag(&mut picker, (360, 205), (390, 230));
        picker.action(Action::Select);
        picker.move_to(Point::new(372, 220));
        assert_eq!(
            count(&paint(&mut picker)?),
            0,
            "Lens revealed a redacted pixel"
        );
        picker.action(Action::Undo);
        assert!(count(&paint(&mut picker)?) >= 16);
        Ok(())
    }

    #[test]
    fn lens_keeps_corner_pixels_centered_at_fractional_display_scale() -> Result<()> {
        let mut frame = Frame::from_bgra(960, 720, vec![0; 960 * 720 * 4])?;
        // At 150% the lens has a 30px gap, 8px padding and 15px cells.
        // Its footer is below the grid even when the lens flips upwards.
        let corners = [
            ((0, 0), (150, 150), 31),
            ((959, 0), (808, 150), 67),
            ((0, 719), (150, 535), 121),
            ((959, 719), (808, 535), 198),
        ];
        for ((x, y), _, blue) in corners {
            frame.pixels_mut()[((y * 960 + x) * 4) as usize] = blue;
        }
        let mut picker = Picker::new(
            Mode::Region,
            Area::new(-960, -140, 960, 720),
            frame,
            vec![],
            Point::new(-960, -140),
            false,
        );
        picker.action(Action::ToggleToolbar);
        picker.display = picker.editor.image().bounds();
        picker.dpi = 1.5;
        let p = Painter::new()?;
        let surface = desktop::Surface::new(960, 720)?;
        for ((x, y), (cx, cy), blue) in corners {
            picker.move_to(Point::new(x, y));
            p.paint(surface.dc, picker.display, 1., |p, r| {
                picker.draw(p, &mut Controls::default(), r, Theme::Light, false)
            })?;
            let center = surface.frame()?.crop(Area::new(cx, cy, 1, 1))?;
            assert_eq!(center.rgb(), [0, 0, blue], "Cursor ({x}, {y})");
        }
        Ok(())
    }

    #[test]
    fn window_hit_tests_respect_z_order_and_virtual_desktop_origin() {
        let target = |handle, x| WindowTarget {
            handle,
            process: 1,
            title: String::new(),
            bounds: Area::new(x, -20, 60, 55),
        };
        let mut picker = Picker::new(
            Mode::Window,
            Area::new(-100, -10, 150, 60),
            Frame::from_bgra(150, 60, vec![0; 150 * 60 * 4]).unwrap(),
            vec![target(3, -50), target(2, -80)],
            Point::new(-45, 20),
            false,
        );
        assert_eq!(picker.target().unwrap().handle, 3);
        assert_eq!(picker.selection(), Some(Area::new(50, 0, 60, 45)));
        picker.move_to(Point::new(25, 2));
        assert_eq!(picker.target().unwrap().handle, 2);
        picker.move_to(Point::new(149, 59));
        assert!(picker.target().is_none());
    }

    fn demo(quick: bool) -> Picker {
        let mut picker = Picker::new(
            Mode::Region,
            Area::new(-900, -40, 200, 120),
            Frame::from_bgra(200, 120, vec![189; 200 * 120 * 4]).unwrap(),
            vec![],
            Point::new(-845, 17),
            quick,
        );
        // Keep handle hit targets deterministic at all test host DPIs.
        picker.display = picker.editor.image().bounds();
        picker.dpi = 1.;
        picker
    }

    fn drag(picker: &mut Picker, a: (i32, i32), b: (i32, i32)) -> bool {
        assert!(picker.begin(Point::new(a.0, a.1), false));
        picker.end(Point::new(b.0, b.1))
    }

    #[test]
    fn quick_save_requires_a_fresh_nonempty_region_and_keeps_preselection_edits() {
        let mut s = demo(true);
        assert!(!drag(&mut s, (30, 60), (30, 60)));
        assert!(s.export().unwrap().is_none());
        s.action(Action::Tool(crate::editor::Tool::SafeBlur));
        assert!(!drag(&mut s, (12, 10), (60, 48)));
        assert!(s.export().unwrap().is_none());
        assert!(s.begin(Point::new(0, 0), true));
        assert!(!s.end(Point::new(12, 10)));
        s.action(Action::Select);
        assert!(drag(&mut s, (80, 80), (10, 10)));
        let crop = s.export().unwrap().unwrap();
        assert!(crop.redacted());
        assert_eq!(crop.image().bounds(), Area::new(0, 0, 71, 71));
        assert_ne!(crop.image().pixels()[0], 189);
        assert!(!drag(&mut s, (80, 80), (94, 98)));
        assert!(!drag(&mut s, (45, 40), (50, 40)));
        assert!(!drag(&mut s, (195, 115), (195, 115)));
        s.action(Action::ClearSelection);
        assert!(s.export().unwrap().is_none());
        s.action(Action::SelectAll);
        assert_eq!(s.selection(), Some(Area::new(0, 0, 200, 120)));
    }

    #[test]
    fn adjust_handles_clamp_to_image_without_drifting_or_moving_marks() {
        let mut s = demo(false);
        assert!(!drag(&mut s, (89, 69), (10, 20)));
        let initial = Area::new(10, 20, 80, 50);
        assert_eq!(s.selection(), Some(initial));
        s.action(Action::Tool(crate::editor::Tool::SafeBlur));
        drag(&mut s, (20, 25), (35, 40));
        let edited = s.export().unwrap().unwrap();
        assert!(edited.redacted());
        s.action(Action::Select);
        assert!(s.begin(Point::new(40, 40), false));
        s.move_to(Point::new(999, 999));
        assert_eq!(s.selection(), Some(Area::new(120, 70, 80, 50)));
        assert!(!s.export().unwrap().unwrap().redacted());
        s.move_to(Point::new(40, 40));
        assert_eq!(s.selection(), Some(initial));
        assert!(!s.end(Point::new(40, 40)));
        assert!(s.export().unwrap().unwrap().image().rgb() == edited.image().rgb());
        drag(&mut s, (89, 40), (999, 80));
        assert_eq!(s.selection(), Some(Area::new(10, 20, 190, 50)));
        drag(&mut s, (10, 20), (-100, -100));
        assert_eq!(s.selection(), Some(Area::new(0, 0, 200, 70)));
        s.nudge(1000, 1000);
        assert_eq!(s.selection(), Some(Area::new(0, 50, 200, 70)));
        s.nudge(-2, -6);
        assert_eq!(s.selection(), Some(Area::new(0, 44, 200, 70)));
        drag(&mut s, (100, 44), (120, 118));
        assert_eq!(s.selection(), Some(Area::new(0, 113, 200, 1)));
    }

    #[test]
    fn interrupted_drags_restore_previous_selection_and_pixels() {
        let mut s = demo(false);
        drag(&mut s, (25, 25), (124, 94));
        let original = s.selection();
        for start in [Point::new(60, 40), Point::new(25, 25), Point::new(180, 105)] {
            assert!(s.begin(start, false));
            s.move_to(Point::new(100, 88));
            assert_ne!(s.selection(), original);
            assert!(s.cancel_drag());
            assert_eq!(s.selection(), original);
        }
        let before = s.export().unwrap().unwrap().image().rgb();
        s.action(Action::Tool(crate::editor::Tool::SafeBlur));
        assert!(s.begin(Point::new(10, 10), false));
        s.move_to(Point::new(60, 44));
        assert!(s.cancel_drag());
        let restored = s.export().unwrap().unwrap();
        assert_eq!(restored.image().rgb(), before);
        assert!(!restored.redacted());
        assert!(!s.cancel_drag());
    }

    #[test]
    fn hiding_and_repositioning_tools_never_affects_the_screenshot() -> Result<()> {
        let frame = Frame::from_bgra(960, 500, vec![85; 960 * 500 * 4])?;
        let bounds = frame.bounds();
        let mut picker = Picker::new(
            Mode::Region,
            bounds,
            frame.clone(),
            vec![],
            Point::new(350, 145),
            false,
        );
        picker.display = bounds;
        picker.dpi = 1.25;
        let mut controls = Controls::default();
        let p = Painter::new()?;
        let surface = desktop::Surface::new(960, 500)?;
        let paint = |picker: &mut Picker, c: &mut Controls| {
            p.paint(surface.dc, bounds, 1., |p, r| {
                picker.draw(p, c, r, Theme::Dark, false)
            })
        };
        paint(&mut picker, &mut controls)?;
        assert!(
            controls
                .anchor(Action::Tool(crate::editor::Tool::SafeBlur))
                .is_some()
        );
        assert!(controls.anchor(Action::Save).is_none());
        let (x, y) = controls.anchor(Action::MoveToolbar).unwrap();
        let grip = Point::new(x as i32 + 10, y as i32 - 10);
        assert!(picker.begin(grip, true));
        picker.move_to(Point::new(180, 347));
        paint(&mut picker, &mut controls)?;
        assert_ne!(controls.anchor(Action::MoveToolbar), Some((x, y)));
        assert!(picker.cancel_drag());
        paint(&mut picker, &mut controls)?;
        assert_eq!(controls.anchor(Action::MoveToolbar), Some((x, y)));
        picker.action(Action::SelectAll);
        paint(&mut picker, &mut controls)?;
        assert!(controls.anchor(Action::Save).is_some());
        assert!(picker.export()?.unwrap().image().pixels() == frame.pixels());
        picker.action(Action::ToggleToolbar);
        paint(&mut picker, &mut controls)?;
        assert!(controls.targets.is_empty());
        picker.action(Action::Tool(crate::editor::Tool::SafeBlur));
        assert!(picker.begin(grip, false));
        picker.end(Point::new(grip.x + 52, grip.y + 10));
        paint(&mut picker, &mut controls)?;
        let final_crop = picker.export()?.unwrap();
        assert!(final_crop.redacted());
        assert!(surface.frame()?.pixels() == final_crop.image().pixels());
        picker.action(Action::ToggleToolbar);
        paint(&mut picker, &mut controls)?;
        assert!(controls.anchor(Action::SaveCopy).is_some());
        assert!(final_crop.image().pixels() == picker.export()?.unwrap().image().pixels());
        Ok(())
    }
}
