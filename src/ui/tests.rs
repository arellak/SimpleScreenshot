use super::*;
use crate::{
    desktop::Surface,
    frame::{Area, Frame, Point},
    paint::regular,
    storage::{Settings, save_png},
};
use anyhow::Result;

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
fn panel_layout_and_shortcut_conflicts() -> Result<()> {
    let mut c = Controls::default();
    let mut settings = Settings::default();
    settings.stats.saved = 42;
    settings.stats.protected = 12;
    settings.stats.copied = 15;
    settings.stats.bytes = 19_432_120;
    settings.stats.by_mode = [23, 11, 6, 2];
    for (name, dpi, bound) in [("panel", 1., true), ("panel-hidpi", 1.5, false)] {
        let panel = Panel {
            settings: &settings,
            folder: r"C:\Users\Sam\Documents\SimpleScreenshot",
            delay: if bound { 0 } else { 10 },
            registered: [true, bound, true, true],
            status: "",
        };
        let frame = render(name, PANEL_WIDTH, PANEL_HEIGHT, dpi, |p, _| {
            panel.draw(p, &mut c);
            Ok(())
        })?;
        let i = (70. * dpi) as usize * frame.width() as usize + (70. * dpi) as usize;
        assert_eq!(&frame.pixels()[i * 4..i * 4 + 4], &[0x62, 0x6f, 9, 255]);
        assert_eq!(c.hit((80., 130.)), Some(Action::Capture(Mode::Region)));
        assert_eq!(c.hit((537., 344.)), Some(Action::ToggleClipboard));
        c.tab(true);
        assert_eq!(c.focus, Some(Action::Quit));
        c.tab(false);
        assert_eq!(c.focus, Some(Action::Delay));
        c.focus = None;
    }
    render("statistics", PANEL_WIDTH, PANEL_HEIGHT, 1., |p, _| {
        draw_stats(p, &mut c, &settings.stats);
        Ok(())
    })?;
    assert_eq!(c.hit((510., 36.)), Some(Action::Stats));
    assert_eq!(c.hit((80., 130.)), None);
    Ok(())
}

#[test]
fn preview_and_export_have_the_same_safe_pixels() -> Result<()> {
    let mut c = Controls::default();
    let mut review = Review::new(Mode::Region, sample()?);
    review.editor.begin(Point::new(535, 13), 2);
    review.editor.extend(Point::new(689, 42));
    review.editor.commit();
    review.editor.tool = Tool::Rectangle;
    review.editor.begin(Point::new(125, 194), 2);
    review.editor.extend(Point::new(274, 252));
    review.editor.commit();
    let preview = render("editor", 920, 586, 1., |p, r| {
        review.draw(p, &mut c, r, 1., true)
    })?;
    let select = Area::new(90, 149, 740, 350);
    assert_eq!(preview.crop(select)?.rgb(), review.editor.image().rgb());
    assert_eq!(c.hit((54., 29.)), Some(Action::Tool(Tool::SafeBlur)));
    assert_eq!(c.hit((879., 34.)), Some(Action::Save));
    let mut review = Review::new(Mode::Region, sample()?);
    render("editor-compact", 570, 430, 1.25, |p, r| {
        review.draw(p, &mut c, r, 1.25, false)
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
            review.draw(p, &mut controls, r, 1., false)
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

#[test]
fn selection_uses_frame_pixels_with_no_overlay_in_output() -> Result<()> {
    let frame = sample()?;
    let bounds = frame.bounds();
    let mut selector = Picker::new(
        Mode::Region,
        bounds,
        frame.clone(),
        vec![],
        Point::new(30, 75),
    );
    selector.anchor = Some(selector.point);
    selector.move_to(Point::new(448, 290));
    let before = frame.crop(selector.selection().unwrap())?;
    render("selection", 740, 350, 1., |p, r| selector.draw(p, r, 1.))?;
    assert_eq!(
        before.rgb(),
        selector.crop(selector.selection().unwrap())?.rgb()
    );
    Ok(())
}
