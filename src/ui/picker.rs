use super::{DEEP, WHITE};
use crate::{
    desktop::{self, WindowTarget},
    frame::{Area, Frame, Point},
    paint::{Painter, Rect, strong},
    storage::Mode,
};
use anyhow::Result;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

pub struct Picker {
    pub mode: Mode,
    pub bounds: Area,
    frame: Frame,
    bitmap: Option<ID2D1Bitmap>,
    windows: Vec<WindowTarget>,
    pub anchor: Option<Point>,
    pub point: Point,
}

impl Picker {
    pub fn new(
        mode: Mode,
        bounds: Area,
        frame: Frame,
        windows: Vec<WindowTarget>,
        cursor: Point,
    ) -> Self {
        Self {
            mode,
            bounds,
            frame,
            windows,
            bitmap: None,
            anchor: None,
            point: bounds.local(bounds.clamp(cursor)),
        }
    }

    pub fn move_to(&mut self, pos: Point) {
        self.point = self.frame.bounds().clamp(pos);
    }

    pub fn target(&self) -> Option<&WindowTarget> {
        let absolute = Point::new(self.point.x + self.bounds.x, self.point.y + self.bounds.y);
        self.windows
            .iter()
            .find(|win| win.bounds.contains(absolute))
    }

    pub fn selection(&self) -> Option<Area> {
        match self.mode {
            Mode::Region => self
                .anchor
                .map(|start| Area::from_pixels(start, self.point)),
            Mode::Window => self
                .target()?
                .bounds
                .intersection(self.bounds)
                .map(|r| r.translated(-self.bounds.x, -self.bounds.y)),
            _ => None,
        }
    }

    pub fn crop(&self, area: Area) -> Result<Frame> {
        self.frame.crop(area)
    }

    pub fn draw(&mut self, p: &Painter, screen: Rect, dpi: f32) -> Result<()> {
        if self.bitmap.is_none() {
            self.bitmap = Some(p.bitmap(&self.frame)?);
        }
        if let Some(bitmap) = &self.bitmap {
            p.draw_bitmap(bitmap, screen, true);
        }
        let area = self.selection();
        let dim = |r| p.tint(r, 0., 0x06161a, 0.48);
        if let Some(area) = area {
            let r = Rect::from(area);
            dim(Rect::new(0., 0., screen.w, r.y));
            dim(Rect::new(0., r.bottom(), screen.w, screen.h - r.bottom()));
            dim(Rect::new(0., r.y, r.x, r.h));
            dim(Rect::new(r.right(), r.y, screen.w - r.right(), r.h));
            p.border(r.inset(-1.5), 0., 3., DEEP);
            p.border(r.inset(-0.5), 0., 1., 0x88ffe1);
        } else {
            dim(screen);
        }
        let (x, y) = (self.point.x as f32, self.point.y as f32);
        if self.mode == Mode::Region {
            p.tint(Rect::new(x, 0., 1., screen.h), 0., WHITE, 0.58);
            p.tint(Rect::new(0., y, screen.w, 1.), 0., WHITE, 0.58);
        }
        let (text, width) = if self.mode == Mode::Window {
            match self.target() {
                Some(t) => (format!("Click to capture   ·   {}", t.title), 365.),
                None => ("Point to a window   ·   Esc cancels".to_owned(), 272.),
            }
        } else if let Some(r) = area {
            (format!("{} × {} px", r.w, r.h), 164.)
        } else {
            ("Drag to select a region   ·   Esc cancels".to_owned(), 301.)
        };

        // Keep the hint on the pointer's actual display even when the virtual
        // desktop includes empty space between monitors.
        let absolute = Point::new(self.bounds.x + self.point.x, self.bounds.y + self.point.y);
        let monitor = desktop::monitor(absolute)
            .map(|m| Area::from(m.rcMonitor))
            .unwrap_or(self.bounds);
        let display = Rect::from(monitor.translated(-self.bounds.x, -self.bounds.y));
        let (w, h) = (width * dpi, 36. * dpi);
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
        p.fill(hint, 7. * dpi, 0x102e2a);
        p.text(
            hint.inset(4. * dpi),
            &text,
            strong((13. * dpi).round() as u8).center(),
            WHITE,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        );
        assert_eq!(picker.target().unwrap().handle, 3);
        assert_eq!(picker.selection(), Some(Area::new(50, 0, 60, 45)));
        picker.move_to(Point::new(25, 2));
        assert_eq!(picker.target().unwrap().handle, 2);
        picker.move_to(Point::new(149, 59));
        assert!(picker.target().is_none());
    }
}
