use super::{Area, Drag, GOLD, ID2D1Bitmap, Mode, Painter, Picker, Point, Rect, Theme};
use crate::paint::monospace;

const RADIUS: i32 = 7;
const SIDE: i32 = 2 * RADIUS + 1;

// Keep the lens on the pointer's monitor. Prefer the lower right, flipping
// independently at each edge. Leave the toolbar clickable even at the top.
fn place(
    display: Area,
    point: Point,
    (w, h): (f32, f32),
    gap: f32,
    toolbar: Option<Rect>,
) -> Option<Rect> {
    let d = Rect::from(display);
    let (x, y) = (point.x as f32, point.y as f32);
    let mut fallback = None;
    for top in [y + gap, y - gap - h] {
        for left in [x + gap, x - gap - w] {
            let r = Rect::new(left, top, w, h);
            if left < d.x || top < d.y || r.right() > d.right() || r.bottom() > d.bottom() {
                continue;
            }
            if let Some(bar) = toolbar
                && left < bar.right()
                && bar.x < r.right()
                && top < bar.bottom()
                && bar.y < r.bottom()
            {
                // The horizontal gap still protects the cursor if there is
                // only enough room alongside it, between the bar and an edge.
                let above = (bar.y - gap / 2. - h).floor();
                let below = (bar.bottom() + gap / 2.).ceil();
                for shifted in [above, below] {
                    if shifted >= d.y && shifted + h <= d.bottom() {
                        fallback.get_or_insert(Rect::new(left, shifted, w, h));
                    }
                }
                continue;
            }
            return Some(r);
        }
    }
    fallback
}

struct Layout {
    card: Rect,
    scale: f32,
    cell: f32,
    pad: f32,
}

impl Picker {
    pub(super) fn lens_visible(&self) -> bool {
        self.lens_layout().is_some()
    }

    fn lens_layout(&self) -> Option<Layout> {
        if self.mode != Mode::Region || !self.select || !self.show_lens {
            return None;
        }
        let toolbar = match self.drag {
            Some(Drag::Adjust { .. } | Drag::Crop { .. }) => None,
            None if !self.toolbar.contains(self.point) => self.toolbar.visible_bounds(),
            _ => return None,
        };
        let (display, dpi) = self.cursor_display();
        // Fit a card and its offset on either side of the screen midpoint,
        // allowing for rounding to whole physical pixels at fractional DPI.
        let scale = dpi
            .min(display.w as f32 / 380.)
            .min(display.h as f32 / 430.);
        let cell = (10. * scale).round();
        if cell < 6. {
            return None;
        }
        let side = SIDE as f32 * cell;
        let pad = (5. * scale).round();
        let footer = (27. * scale).round();
        let size = (side + 2. * pad, pad + side + footer);
        let card = place(display, self.point, size, (20. * scale).round(), toolbar)?;
        Some(Layout {
            card,
            scale,
            cell,
            pad,
        })
    }

    pub(super) fn draw_lens(&self, p: &Painter, bitmap: &ID2D1Bitmap, theme: Theme) {
        let dimensions = self
            .crop
            .filter(|_| matches!(self.drag, Some(Drag::Adjust { .. } | Drag::Crop { .. })))
            .map(|r| format!("{} × {} px", r.w, r.h));
        let Some(Layout {
            card,
            scale,
            cell,
            pad,
        }) = self.lens_layout()
        else {
            if let Some(text) = dimensions {
                self.hint(p, &text, 144.);
            }
            return;
        };
        let colors = theme.palette();
        let side = SIDE as f32 * cell;
        let grid = Rect::new(card.x + pad, card.y + pad, side, side);
        p.tint(card.inset(-3.), 11. * scale, 0x000000, 0.16);
        p.fill(card, 9. * scale, colors.card);
        if self.precision.is_some() {
            p.border(card.inset(1.), 9. * scale, 2., GOLD);
        } else {
            p.border(card.inset(0.5), 9. * scale, 1., colors.line);
        }
        p.fill(grid, 0., colors.raised);

        // Read the edited bitmap, never the original or the shaded overlay.
        // At desktop edges leave missing cells blank so the center stays put.
        let sample = Area::new(self.point.x - RADIUS, self.point.y - RADIUS, SIDE, SIDE);
        if let Some(source) = sample.intersection(self.editor.image().bounds()) {
            let dst = Rect::new(
                grid.x + (source.x - sample.x) as f32 * cell,
                grid.y + (source.y - sample.y) as f32 * cell,
                source.w as f32 * cell,
                source.h as f32 * cell,
            );
            p.draw_pixels(bitmap, source, dst);
        }
        for i in 1..SIDE {
            let offset = i as f32 * cell;
            p.tint(
                Rect::new(grid.x + offset, grid.y, 1., side),
                0.,
                0x777b84,
                0.32,
            );
            p.tint(
                Rect::new(grid.x, grid.y + offset, side, 1.),
                0.,
                0x777b84,
                0.32,
            );
        }
        let center = grid.inset(RADIUS as f32 * cell);
        p.border(center.inset(-1.5), 0., 3., 0x191a20);
        p.border(center.inset(-1.), 0., 2., GOLD);
        let caption = dimensions.unwrap_or_else(|| {
            format!(
                "X {}   Y {}",
                self.bounds.x + self.point.x,
                self.bounds.y + self.point.y
            )
        });
        p.text(
            Rect::new(card.x, grid.bottom(), card.w, card.bottom() - grid.bottom()),
            &caption,
            monospace((13. * scale).round() as u8).center(),
            colors.ink,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{editor::Tool, frame::Frame, ui::Action};

    fn region() -> Picker {
        let frame = Frame::from_bgra(800, 500, vec![0; 800 * 500 * 4]).unwrap();
        let mut picker = Picker::new(
            Mode::Region,
            Area::new(-800, -50, 800, 500),
            frame,
            vec![],
            Point::new(-500, 150),
            true,
        );
        picker.display = picker.editor.image().bounds();
        picker.dpi = 1.5;
        picker
    }

    #[test]
    fn small_shift_movements_accumulate_across_cursor_echoes_and_reverse_cleanly() {
        let mut s = region();
        let origin = Point::new(300, 200);
        assert!(s.set_precision(true));
        for _ in 0..3 {
            assert_eq!(s.pointer_motion(Point::new(301, 199)), origin);
            assert_eq!(s.pointer_motion(origin), origin);
            assert!(!s.set_precision(true));
        }
        let next = s.pointer_motion(Point::new(301, 199));
        assert_eq!(next, Point::new(301, 199));
        s.move_to(next);
        assert_eq!(s.pointer_motion(Point::new(297, 203)), origin);
        s.move_to(origin);
        assert_eq!(s.pointer_motion(Point::new(303, 198)), origin);
        assert!(s.set_precision(false));
        assert_eq!(s.pointer_motion(Point::new(309, 198)), Point::new(309, 198));
        assert!(s.set_precision(true));
        assert_eq!(s.pointer_motion(Point::new(301, 198)), origin);
    }

    #[test]
    fn shift_click_resize_and_quick_save_use_the_magnified_pixel() {
        let mut s = region();
        assert!(s.set_precision(true));
        let from = s.pointer_motion(Point::new(340, 220));
        s.move_to(from);
        assert!(s.begin(s.pointer_position(Point::new(340, 220)), false));
        let raw = Point::new(470, 325);
        let to = s.pointer_motion(raw);
        s.move_to(to);
        assert!(s.end(s.pointer_position(raw)));
        assert_eq!(s.selection(), Some(Area::new(310, 205, 41, 31)));
        assert_eq!(
            s.export().unwrap().unwrap().image().bounds(),
            Area::new(0, 0, 41, 31)
        );
        assert!(s.begin(to, false));
        let resized = s.pointer_motion(Point::new(342, 239));
        assert!(!s.end(resized));
        assert_eq!(s.selection(), Some(Area::new(310, 205, 39, 32)));
    }

    #[test]
    fn shift_only_slows_selection_with_the_lens_visible() {
        let mut s = region();
        let raw = Point::new(340, 220);
        assert!(s.set_precision(true));
        s.toggle_lens();
        assert!(!s.set_precision(true));
        assert_eq!(s.pointer_motion(raw), raw);
        s.toggle_lens();
        assert!(s.set_precision(true));
        s.action(Action::Tool(Tool::SafeBlur));
        assert!(!s.set_precision(true));
        assert_eq!(s.pointer_motion(raw), raw);
        s.action(Action::Select);
        assert!(s.begin(s.point, true));
        assert!(!s.set_precision(true));
        assert_eq!(s.pointer_motion(raw), raw);
        s.cancel_drag();
        s.mode = Mode::Window;
        assert!(!s.set_precision(true));
        assert_eq!(s.pointer_motion(raw), raw);
    }

    #[test]
    fn lens_fits_beside_the_pointer_when_a_low_toolbar_blocks_the_only_quadrant() {
        let display = Area::new(1920, 60, 640, 360);
        let bar = Rect::new(1928., 317., 624., 87.);
        let cursor = Point::new(2240, 221);
        let card = place(display, cursor, (128., 147.), 17., Some(bar)).unwrap();
        assert!(card.x >= 1920. && card.right() <= 2560.);
        assert!(card.y >= 60. && card.bottom() <= bar.y);
        assert!(card.x >= 2257. || card.right() <= 2223.);
    }
}
