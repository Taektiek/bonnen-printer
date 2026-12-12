use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use crate::simulator::font5x7::glyph_columns_msb_top;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonogramPuzzle {
    pub size: usize,
    /// `true` = filled cell in the solution (`size * size`).
    pub solution: Vec<bool>,
    pub row_clues: Vec<Vec<usize>>,
    pub col_clues: Vec<Vec<usize>>,
    pub seed: u64,
}

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0xA24B_AED4_963E_E407))
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

fn line_clues(cells: impl Iterator<Item = bool>) -> Vec<usize> {
    let mut clues = Vec::new();
    let mut run = 0usize;
    for filled in cells {
        if filled {
            run += 1;
        } else if run > 0 {
            clues.push(run);
            run = 0;
        }
    }
    if run > 0 {
        clues.push(run);
    }
    if clues.is_empty() {
        clues.push(0);
    }
    clues
}

static NONOGRAM_CACHE: OnceLock<Mutex<HashMap<(usize, u64), NonogramPuzzle>>> = OnceLock::new();

pub fn generate_nonogram_cached(size: usize, seed: u64) -> NonogramPuzzle {
    let n = size.clamp(5, 10);
    let cache = NONOGRAM_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(p) = guard.get(&(n, seed)) {
            return p.clone();
        }
    }
    let p = generate_nonogram(n, seed);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert((n, seed), p.clone());
    }
    p
}

/// Generate a balanced, clustered Nonogram (Picross) puzzle that fits a 9-pin receipt strip.
pub fn generate_nonogram(size: usize, seed: u64) -> NonogramPuzzle {
    let n = size.clamp(5, 10);
    let mut rng = Rng::new(seed);
    let mut solution = vec![false; n * n];

    // Generate organic clustered runs (around 58% filled) so puzzles are fun to deduce
    for r in 0..n {
        let mut prev = (rng.next_u64() % 100) < 55;
        for c in 0..n {
            let roll = rng.next_u64() % 100;
            let fill = if prev { roll < 68 } else { roll < 42 };
            solution[r * n + c] = fill;
            prev = fill;
        }
        // Guarantee at least one filled cell per row
        if !(0..n).any(|c| solution[r * n + c]) {
            let c = (rng.next_u64() as usize) % n;
            solution[r * n + c] = true;
        }
    }
    // Guarantee at least one filled cell per column
    for c in 0..n {
        if !(0..n).any(|r| solution[r * n + c]) {
            let r = (rng.next_u64() as usize) % n;
            solution[r * n + c] = true;
        }
    }

    let row_clues: Vec<Vec<usize>> = (0..n)
        .map(|r| line_clues((0..n).map(|c| solution[r * n + c])))
        .collect();
    let col_clues: Vec<Vec<usize>> = (0..n)
        .map(|c| line_clues((0..n).map(|r| solution[r * n + c])))
        .collect();

    NonogramPuzzle {
        size: n,
        solution,
        row_clues,
        col_clues,
        seed,
    }
}

fn draw_small_number(img: &mut RgbaImage, val: usize, cx: u32, cy: u32) {
    let black = Rgba([0, 0, 0, 255]);
    let s = val.to_string();
    let total_w = (s.len() as u32) * 6 - 1;
    let x0 = cx.saturating_sub(total_w / 2);
    let y0 = cy.saturating_sub(3);
    for (di, ch) in s.chars().enumerate() {
        let cols = glyph_columns_msb_top(ch);
        for (ci, &col_byte) in cols.iter().enumerate() {
            for row in 0..7 {
                if (col_byte & (1 << (7 - row))) != 0 {
                    let px = x0 + di as u32 * 6 + ci as u32;
                    let py = y0 + row as u32;
                    if px < img.width() && py < img.height() {
                        img.put_pixel(px, py, black);
                    }
                }
            }
        }
    }
}

/// Render a crisp Nonogram (Picross) PNG with row/column clue headers and 5x5 guide lines.
pub fn render_nonogram_png(p: &NonogramPuzzle, show_solution: bool, cell_px: u32) -> Vec<u8> {
    let n = p.size as u32;
    let max_row_clues = p.row_clues.iter().map(|c| c.len()).max().unwrap_or(1) as u32;
    let max_col_clues = p.col_clues.iter().map(|c| c.len()).max().unwrap_or(1) as u32;

    let clue_w = (max_row_clues * 12 + 4).max(18);
    let clue_h = (max_col_clues * 10 + 4).max(16);

    let img_w = clue_w + n * cell_px + 3;
    let img_h = clue_h + n * cell_px + 3;

    let mut img = RgbaImage::from_pixel(img_w, img_h, Rgba([255, 255, 255, 255]));
    let black = Rgba([0, 0, 0, 255]);

    let gx = clue_w;
    let gy = clue_h;

    // Draw row clues
    for (r, clues) in p.row_clues.iter().enumerate() {
        let cy = gy + r as u32 * cell_px + cell_px / 2;
        for (k, &val) in clues.iter().rev().enumerate() {
            let cx = gx.saturating_sub(7 + k as u32 * 11);
            draw_small_number(&mut img, val, cx, cy);
        }
    }

    // Draw column clues
    for (c, clues) in p.col_clues.iter().enumerate() {
        let cx = gx + c as u32 * cell_px + cell_px / 2;
        for (k, &val) in clues.iter().rev().enumerate() {
            let cy = gy.saturating_sub(6 + k as u32 * 9);
            draw_small_number(&mut img, val, cx, cy);
        }
    }

    // Draw grid lines (thicker outer border and 5x5 major lines)
    for i in 0..=n {
        let thick = if i == 0 || i == n || i % 5 == 0 { 2 } else { 1 };
        let x = gx + i * cell_px;
        let y = gy + i * cell_px;
        for t in 0..thick {
            if x + t < img_w {
                for py in gy..=(gy + n * cell_px + 1).min(img_h - 1) {
                    img.put_pixel(x + t, py, black);
                }
            }
            if y + t < img_h {
                for px in gx..=(gx + n * cell_px + 1).min(img_w - 1) {
                    img.put_pixel(px, y + t, black);
                }
            }
        }
    }

    // Fill solution squares when rendering solution
    if show_solution {
        for r in 0..p.size {
            for c in 0..p.size {
                if p.solution[r * p.size + c] {
                    let x0 = gx + c as u32 * cell_px + 2;
                    let y0 = gy + r as u32 * cell_px + 2;
                    let x1 = (gx + (c as u32 + 1) * cell_px).saturating_sub(2);
                    let y1 = (gy + (r as u32 + 1) * cell_px).saturating_sub(2);
                    for py in y0..=y1.min(img_h - 1) {
                        for px in x0..=x1.min(img_w - 1) {
                            img.put_pixel(px, py, black);
                        }
                    }
                }
            }
        }
    }

    let mut png_bytes = Vec::new();
    let dyn_img = DynamicImage::ImageRgba8(img);
    let _ = dyn_img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png);
    png_bytes
}
