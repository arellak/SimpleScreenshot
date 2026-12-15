//! Use Win32 font handles instead of initializing the DirectWrite font cache.
//! The interop DC targets the same bitmap as the shapes, so later content
//! (in particular the shortcut recorder's dimming layer) still covers text.
use super::{Font, Rect};
use anyhow::{Result, ensure};
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::{COLORREF, RECT, SIZE},
        Graphics::{
            Direct2D::{D2D1_DC_INITIALIZE_MODE_COPY, ID2D1GdiInteropRenderTarget},
            Gdi::*,
        },
    },
    core::w,
};

pub(super) struct Text {
    target: ID2D1GdiInteropRenderTarget,
    measure: HDC,
    fonts: HashMap<Font, HFONT>,
    scale: f32,
}

impl Text {
    pub fn new(target: ID2D1GdiInteropRenderTarget) -> Result<Self> {
        let measure = unsafe { CreateCompatibleDC(None) };
        ensure!(
            !measure.is_invalid(),
            "Could not create the font measurement context"
        );
        Ok(Self {
            target,
            measure,
            fonts: HashMap::new(),
            scale: 1.,
        })
    }

    pub fn set_scale(&mut self, scale: f32) {
        if self.scale != scale {
            self.clear();
            self.scale = scale;
        }
    }

    fn clear(&mut self) {
        for (_, font) in self.fonts.drain() {
            unsafe {
                let _ = DeleteObject(font.into());
            }
        }
    }

    fn font(&mut self, mut style: Font) -> HFONT {
        style.center = false;
        let height = (f32::from(style.size) * self.scale).round() as i32;
        *self.fonts.entry(style).or_insert_with(|| unsafe {
            CreateFontW(
                -height.max(1),
                0,
                0,
                0,
                if style.strong { FW_SEMIBOLD } else { FW_NORMAL }.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                if style.monospace {
                    w!("Consolas")
                } else {
                    w!("Segoe UI")
                },
            )
        })
    }

    pub fn width(&mut self, value: &str, style: Font) -> f32 {
        let font = self.font(style);
        let text: Vec<_> = value.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let old = SelectObject(self.measure, font.into());
            let _ = GetTextExtentPoint32W(self.measure, &text, &mut size);
            SelectObject(self.measure, old);
        }
        size.cx as f32 / self.scale
    }

    pub fn draw(&mut self, r: Rect, value: &str, style: Font, rgb: u32) {
        let font = self.font(style);
        let px = |x: f32| (x * self.scale).round() as i32;
        let mut rect = RECT {
            left: px(r.x),
            top: px(r.y),
            right: px(r.right()),
            bottom: px(r.bottom()),
        };
        let mut flags = DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
        if value.contains('\\') {
            flags |= DT_PATH_ELLIPSIS;
        }
        if style.center {
            flags |= DT_CENTER;
        }
        let mut text: Vec<_> = value.encode_utf16().collect();
        unsafe {
            let Ok(dc) = self.target.GetDC(D2D1_DC_INITIALIZE_MODE_COPY) else {
                return;
            };
            let saved = SaveDC(dc);
            if saved != 0 {
                SelectObject(dc, font.into());
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(rgb.swap_bytes() >> 8));
                DrawTextW(dc, &mut text, &mut rect, flags);
                let _ = RestoreDC(dc, saved);
            }
            let _ = self.target.ReleaseDC(Some(&rect));
        }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.measure);
        }
        self.clear();
    }
}
