use anyhow::{Result, ensure};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Physical pixels. The right and bottom edges are exclusive. Desktop
/// coordinates may be negative on monitors above or left of the primary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_pixels(a: Point, b: Point) -> Self {
        Self::new(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs() + 1,
            (a.y - b.y).abs() + 1,
        )
    }

    pub fn right(self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }

    pub fn contains(self, point: Point) -> bool {
        (self.x..self.right()).contains(&point.x) && (self.y..self.bottom()).contains(&point.y)
    }

    pub fn clamp(self, point: Point) -> Point {
        Point::new(
            point.x.clamp(self.x, self.right() - 1),
            point.y.clamp(self.y, self.bottom() - 1),
        )
    }

    pub fn local(self, point: Point) -> Point {
        Point::new(point.x - self.x, point.y - self.y)
    }

    pub fn translated(self, x: i32, y: i32) -> Self {
        Self::new(self.x + x, self.y + y, self.w, self.h)
    }

    pub fn intersection(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let w = self.right().min(other.right()) - x;
        let h = self.bottom().min(other.bottom()) - y;
        (w > 0 && h > 0).then_some(Self::new(x, y, w, h))
    }

    pub fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self::new(
            x,
            y,
            self.right().max(other.right()) - x,
            self.bottom().max(other.bottom()) - y,
        )
    }

    pub fn rows(self, width: u32) -> impl Iterator<Item = std::ops::Range<usize>> {
        (self.y..self.bottom()).map(move |y| {
            let start = (y as usize * width as usize + self.x as usize) * 4;
            start..start + self.w as usize * 4
        })
    }
}

/// Top-down opaque BGRA. No hidden alpha channel or row padding. GDI, the
/// editor preview and the clipboard can all use this exact pixel layout.
#[derive(Clone)]
pub struct Frame {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Frame {
    pub fn byte_len(w: i32, h: i32) -> Result<usize> {
        ensure!(w > 0 && h > 0, "Empty capture");
        let count = i64::from(w) * i64::from(h);
        ensure!(
            count <= 128 * 1024 * 1024,
            "This capture exceeds 128 megapixels. Try a smaller region."
        );
        Ok(count as usize * 4)
    }

    pub fn from_bgra(w: i32, h: i32, mut pixels: Vec<u8>) -> Result<Self> {
        ensure!(
            Self::byte_len(w, h)? == pixels.len(),
            "Unexpected capture buffer size"
        );
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        Ok(Self {
            width: w as u32,
            height: h as u32,
            pixels,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }

    pub fn bounds(&self) -> Area {
        Area::new(0, 0, self.width as i32, self.height as i32)
    }

    pub fn crop(&self, area: Area) -> Result<Self> {
        let len = Self::byte_len(area.w, area.h)?;
        ensure!(
            self.bounds().intersection(area) == Some(area),
            "Selection outside the captured image"
        );
        let mut pixels = Vec::with_capacity(len);
        for row in area.rows(self.width) {
            pixels.extend_from_slice(&self.pixels[row]);
        }
        Ok(Self {
            width: area.w as u32,
            height: area.h as u32,
            pixels,
        })
    }

    pub fn rgb(&self) -> Vec<u8> {
        let mut rgb = Vec::with_capacity(self.pixels.len() / 4 * 3);
        for p in self.pixels.as_chunks::<4>().0 {
            rgb.extend_from_slice(&[p[2], p[1], p[0]]);
        }
        rgb
    }

    /// CF_DIB with a conventional bottom-up, 32 bpp BI_RGB bitmap.
    pub fn dib(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(40 + self.pixels.len());
        for v in [
            40,
            self.width,
            self.height,
            1 | (32 << 16),
            0,
            self.pixels.len() as u32,
            0,
            0,
            0,
            0,
        ] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        for row in self.pixels.chunks_exact(self.width as usize * 4).rev() {
            data.extend_from_slice(row);
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backwards_drag_across_negative_monitor_includes_both_endpoints() {
        let bounds = Area::new(-1920, -160, 4480, 1600);
        let a = bounds.local(Point::new(1, 0));
        let b = bounds.local(Point::new(-2, -2));
        let selected = Area::from_pixels(a, b);
        assert_eq!(selected, Area::new(1918, 158, 4, 3));
        assert_eq!(selected, Area::from_pixels(b, a));
        assert!(selected.contains(a) && selected.contains(b));
        assert!(!selected.contains(Point::new(selected.right(), a.y)));
    }

    #[test]
    fn crop_checks_bounds_and_discards_surrounding_data() {
        let shot = Frame::from_bgra(3, 2, (0..24).collect()).unwrap();
        let cropped = shot.crop(Area::new(1, 0, 2, 2)).unwrap();
        assert_eq!(cropped.rgb(), [6, 5, 4, 10, 9, 8, 18, 17, 16, 22, 21, 20]);
        assert_eq!(
            &cropped.dib()[40..],
            &[
                16, 17, 18, 255, 20, 21, 22, 255, 4, 5, 6, 255, 8, 9, 10, 255
            ]
        );
        for invalid in [
            Area::new(-1, 0, 2, 2),
            Area::new(2, 1, 2, 1),
            Area::new(0, 0, 0, 1),
        ] {
            assert!(shot.crop(invalid).is_err());
        }
        assert!(Frame::from_bgra(1, 1, vec![1, 2]).is_err());
        assert!(Frame::byte_len(i32::MAX, i32::MAX).is_err());
    }
}
