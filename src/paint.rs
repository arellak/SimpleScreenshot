//! Small Direct2D / DirectWrite drawing layer. All UI coordinates are logical
//! pixels. The desktop picker uses a scale of one for pixel-exact selection.
use crate::frame::{Area, Frame};
use anyhow::Result;
use std::{cell::RefCell, collections::HashMap};
use windows::{
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        Gdi::HDC,
    },
    core::w,
};
use windows_numerics::Vector2;

pub type Pos = (f32, f32);

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn center(self) -> Pos {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub fn inset(self, n: f32) -> Self {
        Self::new(self.x + n, self.y + n, self.w - 2. * n, self.h - 2. * n)
    }
    pub fn contains(self, p: Pos) -> bool {
        (self.x..self.right()).contains(&p.0) && (self.y..self.bottom()).contains(&p.1)
    }
    fn raw(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.right(),
            bottom: self.bottom(),
        }
    }
    fn rounded(self, radius: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT {
            rect: self.raw(),
            radiusX: radius,
            radiusY: radius,
        }
    }
}

impl From<Area> for Rect {
    fn from(a: Area) -> Self {
        Self::new(a.x as f32, a.y as f32, a.w as f32, a.h as f32)
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub struct Font {
    size: u8,
    monospace: bool,
    strong: bool,
    center: bool,
}

impl Font {
    pub fn center(self) -> Self {
        Self {
            center: true,
            ..self
        }
    }
}

pub fn regular(size: u8) -> Font {
    Font {
        size,
        monospace: false,
        strong: false,
        center: false,
    }
}
pub fn monospace(size: u8) -> Font {
    Font {
        monospace: true,
        ..regular(size)
    }
}
pub fn strong(size: u8) -> Font {
    Font {
        strong: true,
        ..regular(size)
    }
}

const FORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_IGNORE,
};

fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let [_, r, g, b] = rgb.to_be_bytes();
    D2D1_COLOR_F {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a,
    }
}

fn vector((x, y): Pos) -> Vector2 {
    Vector2 { X: x, Y: y }
}

pub struct Painter {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    write: IDWriteFactory,
    fonts: RefCell<HashMap<Font, IDWriteTextFormat>>,
}

impl Painter {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: FORMAT,
                ..Default::default()
            })?;
            let brush = target.CreateSolidColorBrush(&color(0, 1.), None)?;
            let write = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self {
                target,
                brush,
                write,
                fonts: RefCell::default(),
            })
        }
    }

    pub fn paint<T>(
        &self,
        dc: HDC,
        area: Area,
        scale: f32,
        draw: impl FnOnce(&Self, Rect) -> Result<T>,
    ) -> Result<T> {
        let bounds = Rect::new(0., 0., area.w as f32 / scale, area.h as f32 / scale);
        unsafe {
            self.target.BindDC(dc, &area.into())?;
            self.target.SetDpi(96. * scale, 96. * scale);
            self.target.BeginDraw();
        }
        let result = draw(self, bounds);
        unsafe {
            self.target.EndDraw(None, None)?;
        }
        result
    }

    fn ink(&self, rgb: u32, alpha: f32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&color(rgb, alpha));
        }
        &self.brush
    }

    pub fn clear(&self, rgb: u32) {
        unsafe {
            self.target.Clear(Some(&color(rgb, 1.)));
        }
    }

    pub fn fill(&self, r: Rect, radius: f32, rgb: u32) {
        self.tint(r, radius, rgb, 1.);
    }

    pub fn tint(&self, r: Rect, radius: f32, rgb: u32, alpha: f32) {
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        unsafe {
            if radius == 0. {
                self.target.FillRectangle(&r.raw(), self.ink(rgb, alpha));
            } else {
                self.target
                    .FillRoundedRectangle(&r.rounded(radius), self.ink(rgb, alpha));
            }
        }
    }

    pub fn border(&self, r: Rect, radius: f32, width: f32, rgb: u32) {
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        unsafe {
            self.target
                .DrawRoundedRectangle(&r.rounded(radius), self.ink(rgb, 1.), width, None);
        }
    }

    pub fn line(&self, a: Pos, b: Pos, width: f32, rgb: u32) {
        unsafe {
            self.target
                .DrawLine(vector(a), vector(b), self.ink(rgb, 1.), width, None);
        }
    }

    pub fn polygon(&self, points: &[Pos], rgb: u32) {
        let Some((&start, rest)) = points.split_first() else {
            return;
        };
        unsafe {
            let Ok(path) = self
                .target
                .GetFactory()
                .and_then(|f| f.CreatePathGeometry())
            else {
                return;
            };
            let Ok(sink) = path.Open() else { return };
            sink.BeginFigure(vector(start), D2D1_FIGURE_BEGIN_FILLED);
            for &pt in rest {
                sink.AddLine(vector(pt));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_ok() {
                self.target.FillGeometry(&path, self.ink(rgb, 1.), None);
            }
        }
    }

    pub fn dot(&self, at: Pos, radius: f32, rgb: u32) {
        let circle = D2D1_ELLIPSE {
            point: vector(at),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.target.FillEllipse(&circle, self.ink(rgb, 1.));
        }
    }

    pub fn ring(&self, at: Pos, radius: f32, width: f32, rgb: u32) {
        let circle = D2D1_ELLIPSE {
            point: vector(at),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.target
                .DrawEllipse(&circle, self.ink(rgb, 1.), width, None);
        }
    }

    fn font(&self, style: Font) -> Result<IDWriteTextFormat> {
        if let Some(fmt) = self.fonts.borrow().get(&style) {
            return Ok(fmt.clone());
        }
        unsafe {
            let weight = if style.strong {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            let format = self.write.CreateTextFormat(
                if style.monospace {
                    w!("Consolas")
                } else {
                    w!("Segoe UI")
                },
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                f32::from(style.size),
                w!("en-us"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if style.center {
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            let ellipsis = self.write.CreateEllipsisTrimmingSign(&format)?;
            let trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                // Preserve the last directory when a Windows path is long.
                delimiter: u32::from(b'\\'),
                delimiterCount: 1,
            };
            format.SetTrimming(&trim, &ellipsis)?;
            self.fonts.borrow_mut().insert(style, format.clone());
            Ok(format)
        }
    }

    pub fn text_width(&self, value: &str, style: Font) -> f32 {
        let text: Vec<_> = value.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if let Ok(format) = self.font(style) {
            unsafe {
                if let Ok(layout) = self.write.CreateTextLayout(&text, &format, 4096., 256.) {
                    let _ = layout.GetMetrics(&mut metrics);
                }
            }
        }
        metrics.width.ceil()
    }

    pub fn text(&self, r: Rect, value: &str, style: Font, rgb: u32) {
        if r.w <= 0. || r.h <= 0. || value.is_empty() {
            return;
        }
        if let Ok(format) = self.font(style) {
            let text: Vec<_> = value.encode_utf16().collect();
            unsafe {
                self.target.DrawText(
                    &text,
                    &format,
                    &r.raw(),
                    self.ink(rgb, 1.),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }
    }

    pub fn clipped<T>(&self, r: Rect, draw: impl FnOnce() -> T) -> T {
        unsafe {
            self.target
                .PushAxisAlignedClip(&r.raw(), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let result = draw();
        unsafe {
            self.target.PopAxisAlignedClip();
        }
        result
    }

    pub fn bitmap(&self, frame: &Frame) -> Result<ID2D1Bitmap> {
        let size = D2D_SIZE_U {
            width: frame.width(),
            height: frame.height(),
        };
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: FORMAT,
            dpiX: 96.,
            dpiY: 96.,
        };
        // Frame guarantees height complete rows with exactly 4*width bytes.
        Ok(unsafe {
            self.target.CreateBitmap(
                size,
                Some(frame.pixels().as_ptr().cast()),
                frame.width() * 4,
                &props,
            )?
        })
    }

    pub fn update_bitmap(&self, bitmap: &ID2D1Bitmap, frame: &Frame, area: Area) -> Result<()> {
        anyhow::ensure!(
            frame.bounds().intersection(area) == Some(area),
            "Invalid preview update"
        );
        let destination = D2D_RECT_U {
            left: area.x as u32,
            top: area.y as u32,
            right: area.right() as u32,
            bottom: area.bottom() as u32,
        };
        // The clipped rectangle has a full source row at each y. Pass the
        // entire image pitch even though the update starts partway across.
        let first = (area.y as usize * frame.width() as usize + area.x as usize) * 4;
        let source = &frame.pixels()[first..];
        unsafe {
            bitmap.CopyFromMemory(
                Some(&destination),
                source.as_ptr().cast(),
                frame.width() * 4,
            )?;
        }
        Ok(())
    }

    pub fn draw_bitmap(&self, bitmap: &ID2D1Bitmap, destination: Rect, exact: bool) {
        let interpolation = if exact {
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR
        } else {
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR
        };
        unsafe {
            self.target
                .DrawBitmap(bitmap, Some(&destination.raw()), 1., interpolation, None);
        }
    }
}
