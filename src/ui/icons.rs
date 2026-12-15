use super::GOLD;
use crate::{
    editor::Tool,
    paint::{Painter, Pos, Rect},
    storage::Mode,
};

#[derive(Clone, Copy)]
pub enum Icon {
    Capture(Mode),
    Tool(Tool),
    Folder,
    Clipboard,
    Timer,
    Key,
    CaptureTab,
    Settings,
    Info,
    Code,
    Document,
    External,
    Stats,
    Power,
    Sun,
    Close,
    Grip,
    Arrow,
    Undo,
    Redo,
    Check,
    Down,
    Minus,
    Plus,
}

// All icons share a 24-unit grid and scale with the window's DPI.
pub fn icon(p: &Painter, icon: Icon, center: Pos, size: f32, ink: u32) {
    let k = size / 24.;
    let pt = |x: f32, y: f32| (center.0 + (x - 12.) * k, center.1 + (y - 12.) * k);
    let rect = |x, y, w: f32, h: f32| {
        let (left, top) = pt(x, y);
        Rect::new(left, top, w * k, h * k)
    };
    let segment = |a: Pos, b: Pos| {
        let (start, end) = (pt(a.0, a.1), pt(b.0, b.1));
        p.line(start, end, 1.8 * k, ink);
        p.dot(start, 0.9 * k, ink);
        p.dot(end, 0.9 * k, ink);
    };
    let path = |points: &[Pos]| {
        for pair in points.windows(2) {
            segment(pair[0], pair[1]);
        }
    };

    match icon {
        Icon::Info => {
            p.ring(center, 9.5 * k, 1.8 * k, ink);
            p.dot(pt(12., 7.5), 1.2 * k, ink);
            segment((12., 11.), (12., 16.5));
        }
        Icon::Code => {
            path(&[(7., 7.), (2., 12.), (7., 17.)]);
            path(&[(17., 7.), (22., 12.), (17., 17.)]);
            segment((14., 4.), (10., 20.));
        }
        Icon::Document => {
            path(&[
                (4., 3.),
                (14., 3.),
                (20., 9.),
                (20., 21.),
                (4., 21.),
                (4., 3.),
            ]);
            path(&[(14., 3.), (14., 9.), (20., 9.)]);
            segment((8., 12.5), (16., 12.5));
            segment((8., 16.), (14., 16.));
        }
        Icon::External => {
            path(&[(13., 4.), (20., 4.), (20., 11.)]);
            segment((20., 4.), (9.5, 14.5));
            path(&[(9., 5.), (4., 5.), (4., 20.), (19., 20.), (19., 15.)]);
        }
        Icon::CaptureTab => {
            path(&[
                (2., 8.),
                (2., 6.),
                (7., 6.),
                (9., 3.5),
                (15., 3.5),
                (17., 6.),
                (22., 6.),
                (22., 20.),
                (2., 20.),
                (2., 8.),
            ]);
            p.ring(pt(12., 13.), 4. * k, 1.8 * k, ink);
        }
        Icon::Settings => {
            for (x, y) in [(8., 5.), (16., 12.), (10., 19.)] {
                segment((3., y), (x - 2.5, y));
                p.ring(pt(x, y), 2.4 * k, 1.8 * k, ink);
                segment((x + 2.5, y), (21., y));
            }
        }
        Icon::Stats => {
            for (x, y) in [(5., 14.), (12., 4.), (19., 9.)] {
                segment((x, 20.), (x, y));
            }
        }
        Icon::Power => {
            segment((12., 2.), (12., 11.));
            let mut last = pt(0., 0.);
            for i in 0..=24 {
                let a = (i as f32 * 12. + 36.).to_radians();
                let now = pt(12. + 8.5 * a.sin(), 12.5 - 8.5 * a.cos());
                if i > 0 {
                    p.line(last, now, 1.8 * k, ink);
                }
                last = now;
            }
        }
        Icon::Sun => {
            p.ring(center, 4.2 * k, 1.8 * k, ink);
            for i in 0..8 {
                let a = (i as f32 * 45.).to_radians();
                let at = |r: f32| (12. + a.cos() * r, 12. + a.sin() * r);
                segment(at(8.), at(10.));
            }
        }
        Icon::Grip => {
            for x in [9., 15.] {
                for y in [5., 12., 19.] {
                    p.dot(pt(x, y), 1.5 * k, ink);
                }
            }
        }
        Icon::Close => {
            segment((5., 5.), (19., 19.));
            segment((19., 5.), (5., 19.));
        }
        Icon::Arrow => path(&[(9., 5.), (16., 12.), (9., 19.)]),
        Icon::Capture(Mode::Region) => {
            path(&[(3., 8.), (3., 3.), (8., 3.)]);
            path(&[(16., 3.), (21., 3.), (21., 8.)]);
            path(&[(21., 16.), (21., 21.), (16., 21.)]);
            path(&[(8., 21.), (3., 21.), (3., 16.)]);
            p.dot(center, 3.6 * k, GOLD);
        }
        Icon::Capture(Mode::Window) => {
            p.border(rect(2., 3.5, 20., 17.), 2.4 * k, 1.8 * k, ink);
            segment((2.5, 9.), (21.5, 9.));
            p.dot(pt(5.5, 6.3), 0.8 * k, ink);
            p.dot(pt(8.5, 6.3), 0.8 * k, ink);
        }
        Icon::Capture(Mode::Screen) => {
            p.border(rect(1.7, 3.5, 20.6, 13.4), 2. * k, 1.8 * k, ink);
            segment((12., 17.), (12., 21.));
            segment((7.2, 21.), (16.8, 21.));
        }
        Icon::Capture(Mode::All) => {
            p.border(rect(1., 4., 14., 10.), 1.8 * k, 1.8 * k, ink);
            path(&[(18., 9.), (23., 9.), (23., 19.), (9., 19.), (9., 17.)]);
            segment((16., 19.), (16., 22.));
            segment((12.5, 22.), (19.5, 22.));
        }
        Icon::Folder => {
            path(&[
                (2., 7.),
                (2., 5.),
                (9., 5.),
                (11., 7.),
                (21., 7.),
                (21., 19.),
                (2., 19.),
                (2., 7.),
            ]);
            segment((2., 10.), (21., 10.));
        }
        Icon::Clipboard => {
            path(&[
                (8., 5.),
                (5., 5.),
                (5., 21.),
                (19., 21.),
                (19., 5.),
                (16., 5.),
            ]);
            p.border(rect(8., 2.5, 8., 5.), 1.5 * k, 1.8 * k, ink);
            segment((9., 12.), (15., 12.));
            segment((9., 16.), (13., 16.));
        }
        Icon::Timer => {
            p.ring(pt(12., 13.5), 8. * k, 1.8 * k, ink);
            segment((9., 2.), (15., 2.));
            segment((12., 2.), (12., 5.));
            path(&[(12., 9.), (12., 13.5), (15., 15.5)]);
        }
        Icon::Key => {
            p.border(rect(1., 5., 22., 14.), 2. * k, 1.8 * k, ink);
            for x in [5., 8.5, 12., 15.5, 19.] {
                for y in [9., 12.] {
                    p.dot(pt(x, y), 0.9 * k, ink);
                }
            }
            segment((8., 15.5), (16., 15.5));
        }
        Icon::Tool(Tool::SafeBlur) => {
            for y in 0..4 {
                for x in 0..4 {
                    let r = [1.9, 1.7, 1.3, 1.0][x];
                    p.dot(pt(4.5 + x as f32 * 5., 4.5 + y as f32 * 5.), r * k, ink);
                }
            }
        }
        Icon::Tool(Tool::Line) => {
            segment((4., 20.), (20., 4.));
            p.dot(pt(4., 20.), 2. * k, ink);
            p.dot(pt(20., 4.), 2. * k, ink);
        }
        Icon::Tool(Tool::Rectangle) => p.border(rect(2.5, 4.5, 19., 15.), 1.7 * k, 1.9 * k, ink),
        Icon::Tool(Tool::Pen) => {
            path(&[
                (3., 21.),
                (4.5, 15.),
                (16.5, 3.),
                (21., 7.5),
                (9., 19.5),
                (3., 21.),
            ]);
            segment((14., 5.5), (18.5, 10.));
        }
        Icon::Undo | Icon::Redo => {
            let flip = |x| {
                if matches!(icon, Icon::Undo) {
                    x
                } else {
                    24. - x
                }
            };
            path(&[(flip(8.), 4.), (flip(3.), 9.), (flip(8.), 14.)]);
            path(&[
                (flip(3.), 9.),
                (flip(15.), 9.),
                (flip(18.), 10.),
                (flip(20.), 12.),
                (flip(21.), 15.),
                (flip(21.), 19.),
            ]);
        }
        Icon::Down => path(&[(6., 9.), (12., 15.), (18., 9.)]),
        Icon::Check => path(&[(4., 12.), (10., 18.), (20., 6.)]),
        Icon::Plus | Icon::Minus => {
            segment((5., 12.), (19., 12.));
            if matches!(icon, Icon::Plus) {
                segment((12., 5.), (12., 19.));
            }
        }
    }
}
