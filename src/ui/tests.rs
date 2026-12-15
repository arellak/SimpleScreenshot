use super::*;
use crate::{
    desktop::Surface,
    frame::{Area, Frame, Point},
    paint::regular,
    storage::{Settings, save_png},
};
use anyhow::Result;
const INK: u32 = 0x182b2a;
const SUBTLE: u32 = 0x607270;

// Render directly to an offscreen Windows bitmap. No desktop access, tray
// registration, real settings or clipboard required by the visual smoke test.
fn render(
    name: &str,
    width: i32,
    height: i32,
    dpi: f32,
    draw: impl FnOnce(&Painter, Rect) -> Result<()>,
) -> Result<Frame> {
    let area = Area::new(
        0,
        0,
        (width as f32 * dpi) as i32,
        (height as f32 * dpi) as i32,
    );
    let surface = Surface::new(area.w, area.h)?;
    Painter::new()?.paint(surface.dc, area, dpi, draw)?;
    let frame = surface.frame()?;
    if std::env::var_os("SIMPLE_SCREENSHOT_PREVIEWS").is_some() && !name.is_empty() {
        let out = std::path::Path::new("target/previews");
        let file = save_png(&frame, out)?;
        std::fs::rename(file.path, out.join(format!("{name}.png")))?;
    }
    Ok(frame)
}

fn sample() -> Result<Frame> {
    render("", 740, 350, 1., |p, _| {
        p.clear(0xfaf8f5);
        p.fill(Rect::new(0., 0., 740., 55.), 0., 0x253349);
        p.text(
            Rect::new(25., 0., 250., 55.),
            "Studio calendar",
            strong(18),
            WHITE,
        );
        p.text(
            Rect::new(542., 0., 190., 55.),
            "hello@example.org",
            regular(16),
            WHITE,
        );
        p.text(
            Rect::new(31., 79., 310., 39.),
            "Wednesday, May 6",
            strong(24),
            INK,
        );
        for (i, (hour, label, accent)) in [
            ("09:00", "Planning meeting", 0x557ecb),
            ("10:30", "Design review", 0xce7645),
            ("14:00", "Product walkthrough", 0x318e85),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 138. + i as f32 * 64.;
            p.text(Rect::new(31., y, 75., 44.), hour, regular(15), SUBTLE);
            let block = Rect::new(115., y, 590., 44.);
            p.tint(block, 6., accent, 0.12);
            p.fill(Rect::new(115., y, 4., 44.), 2., accent);
            p.text(Rect::new(138., y, 330., 44.), label, strong(16), INK);
        }
        Ok(())
    })
}

#[test]
fn text_metrics_include_spaces_and_follow_the_current_surface_dpi() -> Result<()> {
    let p = Painter::new()?;
    let surface = Surface::new(480, 128)?;
    for scale in [1., 1.5, 1.25, 1.75, 2., 0.8, 1.] {
        p.paint(surface.dc, Area::new(0, 0, 480, 128), scale, |p, _| {
            let font = crate::paint::monospace(15);
            let cell = p.text_width("M", font);
            assert!(cell > 0.);
            assert!((p.text_width("M M ", font) - 4. * cell).abs() < 0.1);
            // Screen-space advances must agree with the pixels DrawText uses.
            assert!((cell * scale - (cell * scale).round()).abs() < 0.01);
            assert!(
                p.text_width(&delay_label(10), crate::paint::strong(13)) <= panel::DELAY_TEXT.w
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn labels_respect_overlays_alignment_and_literal_ampersands() -> Result<()> {
    let frame = render("", 160, 90, 1.5, |p, _| {
        p.clear(0);
        p.text(Rect::new(0., 0., 160., 30.), "Covered", regular(16), WHITE);
        p.fill(Rect::new(0., 0., 160., 30.), 0., 0);
        p.text(
            Rect::new(40., 30., 80., 30.),
            "&",
            strong(18).center(),
            WHITE,
        );
        p.text(
            Rect::new(40., 60., 80., 30.),
            r"C:\Long & wide\folder\résumé",
            regular(16),
            WHITE,
        );
        Ok(())
    })?;
    let ink = |x, y, w, h| -> Result<bool> {
        Ok(frame
            .crop(Area::new(x, y, w, h))?
            .rgb()
            .iter()
            .any(|&v| v > 32))
    };
    assert!(!ink(0, 0, 240, 45)?);
    assert!(ink(105, 50, 30, 35)?);
    assert!(!ink(0, 45, 95, 45)?);
    assert!(ink(60, 90, 120, 45)?);
    assert!(!ink(0, 90, 60, 45)?);
    assert!(!ink(180, 90, 60, 45)?);
    Ok(())
}

#[test]
fn panel_navigation_keycaps_and_recorder_are_independent() -> Result<()> {
    use crate::{shortcuts::Recording, storage::Theme};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;

    let mut c = Controls::default();
    let mut settings = Settings::default();
    settings.stats.saved = 42;
    settings.stats.protected = 12;
    settings.stats.copied = 15;
    settings.stats.bytes = 19_432_120;
    settings.stats.by_mode = [23, 11, 6, 2];
    let mut pending = Recording::new(Mode::Region);
    pending.record(VK_F9.0, MOD_ALT.0);
    for (name, page, dpi, theme) in [
        ("panel", Page::Capture, 1., Theme::Dark),
        ("panel-light", Page::Capture, 1., Theme::Light),
        ("panel-hidpi", Page::Capture, 1.5, Theme::Dark),
        ("shortcuts", Page::Shortcuts, 1., Theme::Dark),
        ("shortcut-record", Page::Shortcuts, 1., Theme::Dark),
        ("shortcut-light", Page::Shortcuts, 1.5, Theme::Light),
        ("shortcut-empty", Page::Capture, 1., Theme::Dark),
        ("statistics", Page::Stats, 1., Theme::Dark),
        ("settings", Page::Settings, 1., Theme::Dark),
        ("settings-light", Page::Settings, 1., Theme::Light),
        ("about", Page::About, 1., Theme::Dark),
        ("about-light", Page::About, 1.5, Theme::Light),
        ("license", Page::License(0), 1., Theme::Dark),
        ("license-light", Page::License(17), 1.5, Theme::Light),
    ] {
        settings.theme = theme;
        let empty = Recording::new(Mode::Window);
        let recording = match name {
            "shortcut-record" | "shortcut-light" => Some(&pending),
            "shortcut-empty" => Some(&empty),
            _ => None,
        };
        let panel = Panel {
            page,
            recording,
            settings: &settings,
            folder: r"C:\Users\Sam\Documents\SimpleScreenshot",
            delay: if dpi == 1. { 0 } else { 10 },
            registered: [true, dpi == 1., true, true],
            status: "",
        };
        let frame = render(name, PANEL_WIDTH, PANEL_HEIGHT, dpi, |p, _| {
            panel.draw(p, &mut c);
            Ok(())
        })?;
        if recording.is_some() {
            assert!(c.hit((80., 110.)).is_none());
            assert_eq!(
                c.hit((547., 390.)),
                if name == "shortcut-empty" {
                    None
                } else {
                    Some(Action::ApplyShortcut)
                }
            );
            assert_eq!(c.hit((170., 390.)), Some(Action::ClearShortcut));
            continue;
        }
        // Check for duplicate actions too. Tab must be able to advance past
        // the secondary Back control even when Settings is in the sidebar.
        c.focus = None;
        for (i, (_, action)) in c.targets.clone().iter().enumerate() {
            c.tab(false);
            assert_eq!(c.focus, Some(*action), "tab at {i}");
        }
        c.tab(false);
        assert_eq!(c.focus, c.targets.first().map(|(_, a)| *a));
        c.tab(true);
        assert_eq!(c.focus, c.targets.last().map(|(_, a)| *a));
        c.focus = None;
        if let Page::License(start) = page {
            assert_eq!(c.hit((628., 36.)), Some(Action::Back));
            assert_eq!(
                c.hit((662., 467.)),
                Some(Action::ScrollLicense(Page::LICENSE_STEP))
            );
            assert_eq!(c.hit((539., 467.)).is_some(), start > 0);
            assert!(c.hit((80., 110.)).is_none());
            continue;
        }
        let i = (97. * dpi) as usize * frame.width() as usize + (205. * dpi) as usize;
        assert_eq!(c.hit((80., 110.)), Some(Action::Page(Page::Capture)));
        assert_eq!(c.hit((80., 165.)), Some(Action::Page(Page::Shortcuts)));
        match page {
            Page::Capture => {
                let [_, r, g, b] = theme.palette().button.to_be_bytes();
                assert_eq!(&frame.pixels()[i * 4..i * 4 + 4], &[b, g, r, 255]);
                assert_eq!(c.hit((270., 130.)), Some(Action::Capture(Mode::Region)));
                assert_eq!(c.hit((670., 130.)), Some(Action::Shortcut(Mode::Region)));
                assert_eq!(c.hit((225., 241.)), Some(Action::Capture(Mode::Window)));
                assert_eq!(c.hit((660., 241.)), Some(Action::Shortcut(Mode::Window)));
            }
            Page::Stats => assert!(c.hit((510., 136.)).is_none()),
            Page::Settings => {
                assert_eq!(c.hit((669., 230.)), Some(Action::ToggleClipboard));
                assert_eq!(c.hit((659., 41.)), Some(Action::Page(Page::About)));
            }
            Page::About => {
                assert_eq!(c.hit((655., 41.)), Some(Action::Back));
                assert_eq!(c.hit((400., 208.)), Some(Action::OpenRepository));
                assert_eq!(c.hit((400., 288.)), Some(Action::Page(Page::License(0))));
            }
            Page::License(_) => unreachable!(),
            Page::Shortcuts => {
                assert_eq!(c.hit((279., 147.)), Some(Action::Shortcut(Mode::Region)))
            }
        }
    }
    Ok(())
}

#[test]
fn preview_and_export_have_the_same_safe_pixels() -> Result<()> {
    let mut c = Controls::default();
    let mut review = Review::new(Mode::Screen, sample()?);
    review.editor.begin(Point::new(535, 13), 2);
    review.editor.extend(Point::new(689, 42));
    review.editor.commit();
    review.editor.tool = Tool::Rectangle;
    review.editor.begin(Point::new(125, 194), 2);
    review.editor.extend(Point::new(274, 252));
    review.editor.commit();
    let preview = render("editor", 920, 586, 1., |p, r| {
        review.draw(p, &mut c, r, 1., true, Theme::Dark)
    })?;
    let select = Area::new(90, 149, 740, 350);
    assert_eq!(preview.crop(select)?.rgb(), review.editor.image().rgb());
    assert_eq!(c.hit((54., 29.)), Some(Action::Tool(Tool::SafeBlur)));
    assert_eq!(c.hit((879., 34.)), Some(Action::Save));
    let mut review = Review::new(Mode::Screen, sample()?);
    render("editor-compact", 570, 430, 1.25, |p, r| {
        review.draw(p, &mut c, r, 1.25, false, Theme::Light)
    })?;
    Ok(())
}

#[test]
fn cached_preview_tracks_drag_reversal_cancel_undo_and_redo() -> Result<()> {
    let p = Painter::new()?;
    let surface = Surface::new(920, 586)?;
    let mut review = Review::new(Mode::Screen, sample()?);
    let mut controls = Controls::default();
    let mut check = |review: &mut Review| -> Result<()> {
        p.paint(surface.dc, Area::new(0, 0, 920, 586), 1., |p, r| {
            review.draw(p, &mut controls, r, 1., false, Theme::Dark)
        })?;
        let frame = surface.frame()?.crop(Area::new(90, 149, 740, 350))?;
        assert!(frame.pixels() == review.editor.image().pixels());
        Ok(())
    };
    check(&mut review)?;
    for tool in Tool::ALL {
        review.editor.tool = tool;
        review.editor.weight = 10;
        review.editor.begin(Point::new(300, 170), 2);
        review.editor.extend(Point::new(739, 349));
        check(&mut review)?;
        review.editor.extend(Point::new(0, 0));
        review.editor.extend(Point::new(298, 4));
        check(&mut review)?;
        review.editor.commit();
        let committed = review.editor.image().rgb();
        review.editor.undo();
        check(&mut review)?;
        review.editor.redo();
        assert!(
            review.editor.image().rgb() == committed,
            "Replayed {tool:?} differs from drag preview"
        );
        check(&mut review)?;
        review.editor.begin(Point::new(20, 40), 2);
        review.editor.extend(Point::new(699, 308));
        check(&mut review)?;
        review.editor.cancel_mark();
        assert!(review.editor.image().rgb() == committed);
        check(&mut review)?;
    }
    Ok(())
}

fn calendar_desktop() -> Result<Frame> {
    let sample = sample()?;
    render("", 1040, 620, 1., |p, _| {
        p.clear(0xbcc5de);
        p.polygon(
            &[
                (0., 400.),
                (540., 0.),
                (1040., 0.),
                (1040., 300.),
                (130., 620.),
                (0., 620.),
            ],
            0x8596bd,
        );
        p.polygon(
            &[(0., 575.), (1040., 250.), (1040., 620.), (0., 620.)],
            0x596687,
        );
        p.tint(Rect::new(145., 177., 750., 364.), 11., 0x121320, 0.2);
        p.draw_bitmap(&p.bitmap(&sample)?, Rect::new(150., 176., 740., 350.), true);
        Ok(())
    })
}

#[test]
fn region_preview_centers_the_lens_on_the_pixel_under_the_crosshair() -> Result<()> {
    let frame = calendar_desktop()?;
    let point = Point::new(418, 337);
    let expected = frame.crop(Area::new(point.x, point.y, 1, 1))?.rgb();
    let mut picker = Picker::new(
        Mode::Region,
        frame.bounds(),
        frame.clone(),
        vec![],
        point,
        false,
    );
    let preview = render("magnifier", 1040, 620, 1., |p, r| {
        picker.draw(p, &mut Controls::default(), r, Theme::Dark, false)
    })?;
    // Locate the gold marker away from the toolbar without assuming a host DPI.
    let outline = preview
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(i, pixel)| i / 1040 > 180 && **pixel == [0x68, 0xcf, 0xff, 255])
        .map(|(i, _)| Area::new((i % 1040) as i32, (i / 1040) as i32, 1, 1))
        .reduce(Area::union)
        .expect("missing cursor pixel outline");
    let center = Area::new(outline.x + outline.w / 2, outline.y + outline.h / 2, 1, 1);
    assert_eq!(preview.crop(center)?.rgb(), expected);
    assert!(outline.x > point.x);
    assert!(picker.export()?.is_none());
    picker.move_to(Point::new(520, 46));
    assert!(!picker.set_precision(true), "Shift slowed the toolbar");

    // The Shift indicator must leave the sampled pixel and crosshair in place.
    let mut fine = Picker::new(Mode::Region, frame.bounds(), frame, vec![], point, false);
    assert!(fine.set_precision(true));
    let precision = render("precision", 1040, 620, 1., |p, r| {
        fine.draw(p, &mut Controls::default(), r, Theme::Dark, false)
    })?;
    assert!(precision.pixels() != preview.pixels());
    assert_eq!(precision.crop(center)?.rgb(), expected);
    let aim = Area::new(point.x - 6, point.y - 6, 13, 13);
    assert_eq!(precision.crop(aim)?.rgb(), preview.crop(aim)?.rgb());
    Ok(())
}

#[test]
fn regional_tools_work_before_and_after_selection_and_export_only_the_crop() -> Result<()> {
    let frame = calendar_desktop()?;
    let bounds = frame.bounds();
    let mut selector = Picker::new(
        Mode::Region,
        bounds,
        frame.clone(),
        vec![],
        Point::new(450, 215),
        false,
    );
    let drag = |s: &mut Picker, a, b| {
        assert!(s.begin(a, false));
        s.move_to(b);
        assert!(!s.end(b));
    };
    selector.action(Action::Tool(Tool::SafeBlur));
    drag(&mut selector, Point::new(685, 189), Point::new(839, 218));
    assert!(selector.export()?.is_none());
    selector.action(Action::Select);
    drag(&mut selector, Point::new(155, 182), Point::new(882, 519));
    let area = selector.selection().unwrap();
    let expected = Area::new(155, 182, 728, 338);
    assert_eq!(area, expected);
    selector.action(Action::Tool(Tool::Rectangle));
    drag(&mut selector, Point::new(275, 370), Point::new(424, 428));
    let mut controls = Controls::default();
    let preview = render("selection", 1040, 620, 1., |p, screen| {
        selector.draw(p, &mut controls, screen, Theme::Dark, false)
    })?;
    let crop = selector.export()?.unwrap();
    assert!(crop.redacted());
    assert!(preview.crop(area)?.rgb() == crop.image().rgb());
    assert!(frame.crop(area)?.rgb() != crop.image().rgb());
    for action in [
        Action::Select,
        Action::Save,
        Action::SaveCopy,
        Action::Cancel,
        Action::Undo,
        Action::MoveToolbar,
    ] {
        assert!(controls.anchor(action).is_some());
    }
    for tool in Tool::ALL {
        assert!(controls.anchor(Action::Tool(tool)).is_some());
    }
    selector.action(Action::Undo);
    selector.action(Action::Undo);
    let restored = selector.export()?.unwrap();
    assert!(!restored.redacted());
    assert!(frame.crop(area)?.rgb() == restored.image().rgb());
    selector.action(Action::Redo);
    selector.action(Action::Redo);
    assert!(selector.export()?.unwrap().image().rgb() == crop.image().rgb());
    Ok(())
}
