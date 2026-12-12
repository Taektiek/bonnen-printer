//! Shared black/white bitmap grid renderer for grid puzzles: cell borders
//! (optionally thicker at given boundaries), filled cells and 5×7 dot-matrix
//! digits/letters centered in cells.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use crate::simulator::font5x7::glyph_columns_msb_top;

const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

pub struct GridRenderer {
    img: RgbaImage,
    pub size: usize,
    pub cell_px: u32,
    /// Pixel position of each vertical/horizontal boundary (size + 1 entries).
    line_pos: Vec<u32>,
    /// Thickness of each boundary (size + 1 entries).
    thick: Vec<u32>,
}

impl GridRenderer {
    pub fn new(size: usize, cell_px: u32) -> Self {
        let mut r = Self {
            img: RgbaImage::new(0, 0),
            size,
            cell_px,
            line_pos: vec![0; size + 1],
            thick: vec![1; size + 1],
        };
        r.rebuild();
        r
    }

    /// Make the boundary after cell `idx` (0-based, `idx == size` = outer border) thick.
    pub fn thick_boundary(&mut self, idx: usize) {
        if idx <= self.size {
            self.thick[idx] = 3;
            self.rebuild();
        }
    }

    fn rebuild(&mut self) {
        let mut cur = 0u32;
        for i in 0..=self.size {
            self.line_pos[i] = cur;
            cur += self.thick[i] + self.cell_px;
        }
        let dim = self.line_pos[self.size] + self.thick[self.size];
        self.img = RgbaImage::from_pixel(dim, dim, WHITE);
        for i in 0..=self.size {
            let p = self.line_pos[i];
            for t in 0..self.thick[i] {
                for k in 0..dim {
                    self.img.put_pixel(p + t, k, BLACK);
                    self.img.put_pixel(k, p + t, BLACK);
                }
            }
        }
    }

    /// Draw a 3px border around the rectangle of cells (r, c, w, h).
    pub fn rect_border(&mut self, r: usize, c: usize, w: usize, h: usize) {
        let x0 = self.line_pos[c];
        let y0 = self.line_pos[r];
        let x1 = self.line_pos[c + w] + self.thick[c + w].saturating_sub(1);
        let y1 = self.line_pos[r + h] + self.thick[r + h].saturating_sub(1);
        let (dim, _) = self.img.dimensions();
        let mut line = |x0: u32, y0: u32, x1: u32, y1: u32| {
            for y in y0..=y1.min(dim - 1) {
                for x in x0..=x1.min(dim - 1) {
                    self.img.put_pixel(x, y, BLACK);
                }
            }
        };
        for t in 0..3 {
            line(x0, y0 + t, x1, y0 + t); // top
            line(x0, y1.saturating_sub(t), x1, y1.saturating_sub(t)); // bottom
            line(x0 + t, y0, x0 + t, y1); // left
            line(x1.saturating_sub(t), y0, x1.saturating_sub(t), y1); // right
        }
    }

    pub fn fill_cell(&mut self, r: usize, c: usize) {
        let x0 = self.line_pos[c] + self.thick[c];
        let y0 = self.line_pos[r] + self.thick[r];
        let x1 = self.line_pos[c + 1];
        let y1 = self.line_pos[r + 1];
        for y in y0..y1 {
            for x in x0..x1 {
                self.img.put_pixel(x, y, BLACK);
            }
        }
    }

    /// Draw a centered 5×7 glyph (digit or letter) in a cell.
    pub fn glyph(&mut self, r: usize, c: usize, ch: char) {
        let scale = if self.cell_px >= 19 { 2u32 } else { 1u32 };
        let gw = 5 * scale;
        let gh = 7 * scale;
        let cols = glyph_columns_msb_top(ch);
        let ox = self.line_pos[c] + self.thick[c] + (self.cell_px.saturating_sub(gw)) / 2;
        let oy = self.line_pos[r] + self.thick[r] + (self.cell_px.saturating_sub(gh)) / 2;
        let (w, h) = self.img.dimensions();
        for (ci, &col_byte) in cols.iter().enumerate() {
            for row in 0..7 {
                if (col_byte & (1 << (7 - row))) != 0 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px = ox + ci as u32 * scale + dx;
                            let py = oy + row as u32 * scale + dy;
                            if px < w && py < h {
                                self.img.put_pixel(px, py, BLACK);
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn digit(&mut self, r: usize, c: usize, d: u8) {
        if (1..=9).contains(&d) {
            self.glyph(r, c, (b'0' + d) as char);
        }
    }

    /// Draw a two-digit number (scale 1) centered in a cell.
    pub fn digits2(&mut self, r: usize, c: usize, value: u16) {
        let d1 = (b'0' + (value / 10) as u8) as char;
        let d2 = (b'0' + (value % 10) as u8) as char;
        let x0 = self.line_pos[c] + self.thick[c];
        let y0 = self.line_pos[r] + self.thick[r];
        let ox = x0 + (self.cell_px.saturating_sub(11)) / 2;
        let oy = y0 + (self.cell_px.saturating_sub(7)) / 2;
        let (w, h) = self.img.dimensions();
        for (i, ch) in [d1, d2].iter().enumerate() {
            let cols = glyph_columns_msb_top(*ch);
            for (ci, &col_byte) in cols.iter().enumerate() {
                for row in 0..7 {
                    if (col_byte & (1 << (7 - row))) != 0 {
                        let px = ox + (i as u32) * 6 + ci as u32;
                        let py = oy + row as u32;
                        if px < w && py < h {
                            self.img.put_pixel(px, py, BLACK);
                        }
                    }
                }
            }
        }
    }

    pub fn to_png(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let dyn_img = DynamicImage::ImageRgba8(self.img.clone());
        let _ = dyn_img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png);
        bytes
    }
}
