use crate::frame::{Area, Frame, Point};
use std::sync::{Arc, LazyLock};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, PixmapMut, Stroke, Transform};

pub const COLORS: [u32; 6] = [0xe83943, 0xffb400, 0x008965, 0x2472eb, 0x18202d, 0xffffff];
pub const WEIGHTS: [u8; 3] = [2, 5, 10];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    SafeBlur,
    Line,
    Rectangle,
    Pen,
}

impl Tool {
    pub const ALL: [Self; 4] = [Self::SafeBlur, Self::Line, Self::Rectangle, Self::Pen];

    pub fn label(self) -> &'static str {
        match self {
            Self::SafeBlur => "Safe blur",
            Self::Line => "Line",
            Self::Rectangle => "Rectangle",
            Self::Pen => "Pen",
        }
    }
}

struct Mark {
    tool: Tool,
    color: u32,
    weight: u8,
    margin: i32,
    points: Vec<Point>,
}

impl Mark {
    fn extent(&self, image: &Frame) -> Area {
        // Every input point was clamped to the image. Include rounded caps
        // and antialiasing so dragging never leaves a trace at old positions.
        let mut area = Area::from_pixels(self.points[0], self.points[0]);
        for &pt in &self.points[1..] {
            area = area.union(Area::from_pixels(pt, pt));
        }
        let pad = match self.tool {
            Tool::SafeBlur => self.margin,
            _ => i32::from(self.weight) / 2 + 2,
        };
        Area::new(
            area.x - pad,
            area.y - pad,
            area.w + pad * 2,
            area.h + pad * 2,
        )
        .intersection(image.bounds())
        .unwrap()
    }

    fn apply(&self, image: &mut Frame) {
        let start = self.points[0];
        let end = *self.points.last().unwrap();
        if self.tool == Tool::SafeBlur {
            redact(image, self.extent(image));
            return;
        }

        let (w, h) = (image.width(), image.height());
        let Some(mut map) = PixmapMut::from_bytes(image.pixels_mut(), w, h) else {
            return;
        };
        let mut paint = Paint::default();
        // tiny-skia uses RGBA. Swap red and blue in the ink to draw into BGRA.
        let [_, r, g, b] = self.color.to_be_bytes();
        paint.set_color_rgba8(b, g, r, 255);
        paint.anti_alias = true;
        let width = f32::from(self.weight);
        let x = |p: Point| p.x as f32 + 0.5;
        let y = |p: Point| p.y as f32 + 0.5;
        if self.points.len() == 1 || (start == end && self.tool != Tool::Pen) {
            if let Some(dot) = PathBuilder::from_circle(x(start), y(start), width / 2.0) {
                map.fill_path(&dot, &paint, FillRule::Winding, Transform::identity(), None);
            }
            return;
        }

        let mut path = PathBuilder::new();
        path.move_to(x(start), y(start));
        if self.tool == Tool::Rectangle {
            path.line_to(x(end), y(start));
            path.line_to(x(end), y(end));
            path.line_to(x(start), y(end));
            path.close();
        } else {
            for &point in &self.points[1..] {
                path.line_to(x(point), y(point));
            }
        }
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        if let Some(path) = path.finish() {
            map.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }
}

// Frosted appearance made entirely from coordinates. No averaging, edge
// sampling, alpha blending or image-derived colors anywhere in the mask.
fn redact(image: &mut Frame, area: Area) {
    const TILE: usize = 128;
    static FROST: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let mut tile = Vec::with_capacity(TILE * TILE * 4);
        for y in 0..TILE {
            for x in 0..TILE {
                let t = std::f32::consts::TAU / TILE as f32;
                let (u, v) = (x as f32 * t, y as f32 * t);
                let shade = (79.0
                    + 8.0 * (u + v).sin()
                    + 6.0 * (3.0 * u - 2.0 * v).cos()
                    + 4.0 * (2.0 * u + 5.0 * v).sin()
                    + (((x * 37) ^ (y * 19)) % 7) as f32) as u8;
                tile.extend_from_slice(&[shade + 15, shade + 5, shade - 7, 255]);
            }
        }
        tile
    });
    let stride = image.width() as usize * 4;
    for y in area.y as usize..area.bottom() as usize {
        let row = &mut image.pixels_mut()[y * stride..(y + 1) * stride];
        let mut x = area.x as usize;
        while x < area.right() as usize {
            let n = (TILE - x % TILE).min(area.right() as usize - x);
            let offset = ((y % TILE) * TILE + x % TILE) * 4;
            row[x * 4..(x + n) * 4].copy_from_slice(&FROST[offset..offset + n * 4]);
            x += n;
        }
    }
}

/// During a drag, restore only the rectangle touched by the previous preview.
/// This scratch buffer is discarded on mouse-up, even for long pen strokes.
struct Draft {
    mark: Mark,
    underlay: Vec<u8>,
    area: Area,
}

impl Draft {
    fn paint(&mut self, frame: &mut Frame) {
        self.area = self.mark.extent(frame);
        self.underlay.clear();
        for row in self.area.rows(frame.width()) {
            self.underlay.extend_from_slice(&frame.pixels()[row]);
        }
        self.mark.apply(frame);
    }

    fn restore(&self, frame: &mut Frame) {
        let original = self.underlay.chunks_exact(self.area.w as usize * 4);
        for (row, data) in self.area.rows(frame.width()).zip(original) {
            frame.pixels_mut()[row].copy_from_slice(data);
        }
    }
}

/// Undo stores operations. The two images share their allocation until the
/// first edit. The exported buffer is also the on-screen preview.
pub struct Editor {
    original: Arc<Frame>,
    base_redacted: bool,
    rendered: Arc<Frame>,
    history: Vec<Mark>,
    redo: Vec<Mark>,
    draft: Option<Draft>,
    changed: Option<Area>,
    pub tool: Tool,
    pub color: u32,
    pub weight: u8,
}

impl Editor {
    pub fn new(frame: Frame) -> Self {
        let frame = Arc::new(frame);
        Self {
            rendered: Arc::clone(&frame),
            original: frame,
            base_redacted: false,
            history: vec![],
            redo: vec![],
            draft: None,
            changed: None,
            tool: Tool::SafeBlur,
            color: COLORS[0],
            weight: WEIGHTS[1],
        }
    }

    pub fn image(&self) -> &Frame {
        &self.rendered
    }
    pub fn take_changes(&mut self) -> Option<Area> {
        self.changed.take()
    }
    fn invalidate(&mut self, area: Area) {
        self.changed = Some(self.changed.map_or(area, |prev| prev.union(area)));
    }
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn is_drawing(&self) -> bool {
        self.draft.is_some()
    }

    pub fn redacted(&self) -> bool {
        self.base_redacted
            || self
                .history
                .iter()
                .chain(self.draft.iter().map(|d| &d.mark))
                .any(|m| m.tool == Tool::SafeBlur)
    }

    /// Only the flattened selection can leave the desktop overlay. A retry
    /// after a write error has neither off-crop pixels nor a hidden original.
    pub fn cropped(&self, selection: Area) -> anyhow::Result<Self> {
        let mut crop = Self::new(self.image().crop(selection)?);
        crop.base_redacted = self.base_redacted
            || self
                .history
                .iter()
                .chain(self.draft.iter().map(|d| &d.mark))
                .any(|m| {
                    m.tool == Tool::SafeBlur
                        && m.extent(self.image()).intersection(selection).is_some()
                });
        Ok(crop)
    }

    pub fn begin(&mut self, point: Point, margin: i32) {
        if self.is_drawing() || !self.original.bounds().contains(point) {
            return;
        }
        let mark = Mark {
            tool: self.tool,
            color: self.color,
            weight: self.weight,
            margin: margin.max(2),
            points: vec![point],
        };
        let mut draft = Draft {
            mark,
            underlay: Vec::new(),
            area: Area::default(),
        };
        draft.paint(Arc::make_mut(&mut self.rendered));
        self.invalidate(draft.area);
        self.draft = Some(draft);
    }

    pub fn extend(&mut self, point: Point) {
        let Some(draft) = &mut self.draft else { return };
        let point = self.original.bounds().clamp(point);
        if draft.mark.points.last() == Some(&point) {
            return;
        }
        let frame = Arc::make_mut(&mut self.rendered);
        let old = draft.area;
        draft.restore(frame);
        if draft.mark.tool != Tool::Pen {
            draft.mark.points.truncate(1);
        }
        draft.mark.points.push(point);
        draft.paint(frame);
        let changed = old.union(draft.area);
        self.invalidate(changed);
    }

    pub fn commit(&mut self) {
        if let Some(draft) = self.draft.take() {
            self.history.push(draft.mark);
            self.redo.clear();
        }
    }

    pub fn cancel_mark(&mut self) {
        if let Some(draft) = self.draft.take() {
            draft.restore(Arc::make_mut(&mut self.rendered));
            self.invalidate(draft.area);
        }
    }

    pub fn undo(&mut self) {
        if self.is_drawing() {
            self.cancel_mark();
        } else if let Some(mark) = self.history.pop() {
            self.redo.push(mark);
            let frame = Arc::make_mut(&mut self.rendered);
            frame.pixels_mut().copy_from_slice(self.original.pixels());
            for mark in &self.history {
                mark.apply(frame);
            }
            self.changed = Some(frame.bounds());
        }
    }

    pub fn redo(&mut self) {
        if !self.is_drawing()
            && let Some(mark) = self.redo.pop()
        {
            self.invalidate(mark.extent(&self.rendered));
            mark.apply(Arc::make_mut(&mut self.rendered));
            self.history.push(mark);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank(value: u8) -> Frame {
        Frame::from_bgra(40, 30, vec![value; 40 * 30 * 4]).unwrap()
    }

    fn draw(editor: &mut Editor, tool: Tool) {
        editor.tool = tool;
        editor.begin(Point::new(31, 25), 2);
        editor.extend(Point::new(10, 4));
        editor.commit();
    }

    #[test]
    fn protected_pixels_depend_only_on_coordinates_including_both_edges() {
        let mut a = Editor::new(blank(0));
        let mut b = Editor::new(blank(255));
        draw(&mut a, Tool::SafeBlur);
        draw(&mut b, Tool::SafeBlur);
        let masked = Area::new(8, 2, 26, 26);
        for y in 0..30 {
            for x in 0..40 {
                let i = (y * 40 + x) as usize * 4;
                let px = &a.image().pixels()[i..i + 4];
                let other = &b.image().pixels()[i..i + 4];
                assert_eq!(px[3], 255);
                if masked.contains(Point::new(x, y)) {
                    assert_eq!(px, other);
                } else {
                    assert_eq!(px, [0, 0, 0, 255]);
                    assert_eq!(other, [255; 4]);
                }
            }
        }
    }

    #[test]
    fn full_redaction_is_source_independent_even_with_an_annotation_on_top() {
        let result = |value| {
            let mut editor =
                Editor::new(Frame::from_bgra(300, 240, vec![value; 300 * 240 * 4]).unwrap());
            editor.begin(Point::new(0, 0), 2);
            editor.extend(Point::new(500, 500));
            editor.commit();
            draw(&mut editor, Tool::Pen);
            assert!(editor.redacted());
            (editor.image().rgb(), editor.image().dib())
        };
        assert_eq!(result(0), result(247));
    }

    #[test]
    fn history_replays_each_tool_and_invalidates_redo_after_new_mark() {
        let mut e = Editor::new(blank(14));
        for tool in Tool::ALL {
            let before = e.image().rgb();
            draw(&mut e, tool);
            let after = e.image().rgb();
            assert_ne!(before, after);
            e.undo();
            assert_eq!(e.image().rgb(), before);
            assert!(e.can_redo());
            assert!(!e.redacted());
            e.redo();
            assert_eq!(e.image().rgb(), after);
            e.undo();
        }
        e.begin(Point::new(0, 0), 2);
        e.commit();
        assert!(!e.can_redo());
        assert_ne!(e.image().pixels()[0], 14);
    }

    #[test]
    fn line_rectangle_and_pen_follow_their_geometry_and_ink() {
        let mut editor = Editor::new(blank(255));
        editor.color = 0x1265ed;
        let rgb_at = |e: &Editor, x: usize, y: usize| {
            let i = (y * 40 + x) * 3;
            let data = e.image().rgb();
            [data[i], data[i + 1], data[i + 2]]
        };
        let ink = [0x12, 0x65, 0xed];
        draw(&mut editor, Tool::Rectangle);
        assert_eq!(rgb_at(&editor, 10, 14), ink);
        assert_eq!(rgb_at(&editor, 20, 14), [255; 3]);
        editor.undo();
        draw(&mut editor, Tool::Line);
        assert_eq!(rgb_at(&editor, 20, 14), ink);
        assert_eq!(rgb_at(&editor, 10, 14), [255; 3]);
        editor.undo();
        editor.tool = Tool::Pen;
        editor.begin(Point::new(4, 4), 2);
        editor.extend(Point::new(4, 24));
        editor.extend(Point::new(33, 24));
        editor.commit();
        assert_eq!(rgb_at(&editor, 4, 14), ink);
        assert_eq!(rgb_at(&editor, 22, 24), ink);
        assert_eq!(rgb_at(&editor, 20, 15), [255; 3]);
    }

    #[test]
    fn canceled_draft_restores_previous_flattened_result() {
        let mut e = Editor::new(blank(255));
        draw(&mut e, Tool::Rectangle);
        let before = e.image().rgb();
        e.tool = Tool::SafeBlur;
        e.begin(Point::new(38, 29), 3);
        e.extend(Point::new(-1, -2));
        e.cancel_mark();
        assert_eq!(before, e.image().rgb());
        assert!(!e.redacted());
    }
}
