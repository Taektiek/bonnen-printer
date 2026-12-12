//! Bingo: a 5×5 bingo card with B-I-N-G-O columns. Each column draws 5
//! distinct numbers from its own range (B=1..=15, I=16..=30, N=31..=45,
//! G=46..=60, O=61..=75); the center cell is free. Rendered as plain text
//! for the printer plus a small bitmap thumbnail for the visual picker.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use super::rng::Rng;
use crate::simulator::font5x7::glyph_columns_msb_top;

/// Column header letters, left to right.
pub const COLUMN_LETTERS: [char; 5] = ['B', 'I', 'N', 'G', 'O'];

/// Inclusive number range per column (B, I, N, G, O).
pub const COLUMN_RANGES: [(u8, u8); 5] = [(1, 15), (16, 30), (31, 45), (46, 60), (61, 75)];

/// Bingo cards are always 5×5.
pub const BINGO_SIZE: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BingoPuzzle {
    pub size: usize,
    /// Row-major cells (`size * size`); the free center cell is stored as `0`.
    pub cells: Vec<u8>,
    pub seed: u64,
}

static CACHE: OnceLock<Mutex<HashMap<(usize, u64), BingoPuzzle>>> = OnceLock::new();

pub fn generate_bingo_cached(size: usize, seed: u64) -> BingoPuzzle {
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(p) = g.get(&(size, seed)) {
            return p.clone();
        }
    }
    let p = generate_bingo(size, seed);
    if let Ok(mut g) = cache.lock() {
        if g.len() > 64 {
            g.clear();
        }
        g.insert((size, seed), p.clone());
    }
    p
}

/// Generate a deterministic 5×5 bingo card: per column, shuffle the column's
/// 15-number range and take the first 5; the center cell becomes the free cell.
pub fn generate_bingo(size: usize, seed: u64) -> BingoPuzzle {
    // Bingo cards are always 5×5; `size` is only accepted for registry uniformity.
    let _ = size;
    let n = BINGO_SIZE;
    let mut rng = Rng::new(seed);
    let mut cells = vec![0u8; n * n];
    for (c, &(lo, hi)) in COLUMN_RANGES.iter().enumerate() {
        let mut pool: Vec<u8> = (lo..=hi).collect();
        rng.shuffle(&mut pool);
        for r in 0..n {
            cells[r * n + c] = pool[r];
        }
    }
    // Free center cell (row 2, col 2).
    cells[2 * n + 2] = 0;
    BingoPuzzle {
        size: n,
        cells,
        seed,
    }
}

/// Check a card against all bingo rules: 5×5, free center, and per column 5
/// distinct numbers within the column's range.
pub fn validate_bingo(p: &BingoPuzzle) -> bool {
    if p.size != BINGO_SIZE || p.cells.len() != p.size * p.size {
        return false;
    }
    if p.cells[2 * p.size + 2] != 0 {
        return false;
    }
    for (c, &(lo, hi)) in COLUMN_RANGES.iter().enumerate() {
        let mut seen = [false; 76]; // values are 1..=75
        for r in 0..p.size {
            if r == 2 && c == 2 {
                continue; // free cell, checked above
            }
            let v = p.cells[r * p.size + c];
            if v < lo || v > hi || seen[v as usize] {
                return false;
            }
            seen[v as usize] = true;
        }
    }
    true
}

/// Plain-text lines for the printer (44-column paper): a B I N G O header line
/// plus 5 rows of 3-char-wide, space-separated columns. `show_solution` is
/// accepted for registry uniformity but ignored — a bingo card has no separate
/// solution rendering.
pub fn render_bingo_lines(p: &BingoPuzzle, show_solution: bool) -> Vec<String> {
    let _ = show_solution;
    let n = p.size;
    let mut lines = Vec::new();
    let mut header = String::new();
    for (c, letter) in COLUMN_LETTERS.iter().enumerate() {
        if c > 0 {
            header.push(' ');
        }
        header.push_str(&format!("{:^3}", letter));
    }
    lines.push(header.trim_end().to_string());
    for r in 0..n {
        let mut line = String::new();
        for c in 0..n {
            if c > 0 {
                line.push(' ');
            }
            let v = p.cells[r * n + c];
            let cell = if v == 0 {
                "VRIJ".to_string()
            } else {
                format!("{v}")
            };
            line.push_str(&format!("{:>3}", cell));
        }
        lines.push(line.trim_end().to_string());
    }
    lines
}

/// Bitmap thumbnail for the visual picker: a header row with the letters
/// B I N G O above a 5×5 grid of cells holding the numbers (1- or 2-digit) and
/// a '*' in the free center cell. Drawn directly with the `image` crate
/// because the header row makes the card 5×6 rather than square.
pub fn render_bingo_png(p: &BingoPuzzle, cell_px: u32) -> Vec<u8> {
    let white = Rgba([255, 255, 255, 255]);
    let black = Rgba([0, 0, 0, 255]);
    let n = p.size as u32;
    let cell = cell_px.max(9);
    let pad = 2u32;
    let header_h = 10u32;
    let w = pad * 2 + n * cell + 1;
    let h = pad * 2 + header_h + n * cell + 1;
    let mut img = RgbaImage::from_pixel(w, h, white);

    fn draw_glyph(
        img: &mut RgbaImage,
        ch: char,
        ox: u32,
        oy: u32,
        scale: u32,
        black: Rgba<u8>,
    ) {
        let (w, h) = img.dimensions();
        let cols = glyph_columns_msb_top(ch);
        for (ci, &col_byte) in cols.iter().enumerate() {
            for row in 0..7 {
                if (col_byte & (1 << (7 - row))) != 0 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px = ox + ci as u32 * scale + dx;
                            let py = oy + row as u32 * scale + dy;
                            if px < w && py < h {
                                img.put_pixel(px, py, black);
                            }
                        }
                    }
                }
            }
        }
    }

    // Grid lines: verticals and horizontals around the 5×5 cells.
    for c in 0..=n {
        let x = pad + c * cell;
        for y in (pad + header_h)..h {
            img.put_pixel(x, y, black);
        }
    }
    for r in 0..=n {
        let y = pad + header_h + r * cell;
        for x in pad..w {
            img.put_pixel(x, y, black);
        }
    }

    // Header letters centered over each column.
    for (c, letter) in COLUMN_LETTERS.iter().enumerate() {
        let ox = pad + c as u32 * cell + (cell.saturating_sub(5)) / 2;
        let oy = pad + (header_h.saturating_sub(7)) / 2;
        draw_glyph(&mut img, *letter, ox, oy, 1, black);
    }

    // Cell contents: numbers (1 or 2 digits) and '*' in the free center cell.
    for r in 0..p.size {
        for c in 0..p.size {
            let v = p.cells[r * p.size + c];
            let x0 = pad + c as u32 * cell + 1;
            let y0 = pad + header_h + r as u32 * cell + 1;
            if v == 0 {
                let scale = if cell >= 16 { 2 } else { 1 };
                let gw = 5 * scale;
                let gh = 7 * scale;
                let ox = x0 + cell.saturating_sub(gw) / 2;
                let oy = y0 + cell.saturating_sub(gh) / 2;
                draw_glyph(&mut img, '*', ox, oy, scale, black);
            } else if v >= 10 {
                // Two digits side by side at scale 1 (11px wide).
                let ox = x0 + cell.saturating_sub(11) / 2;
                let oy = y0 + cell.saturating_sub(7) / 2;
                draw_glyph(&mut img, (b'0' + v / 10) as char, ox, oy, 1, black);
                draw_glyph(&mut img, (b'0' + v % 10) as char, ox + 6, oy, 1, black);
            } else {
                let scale = if cell >= 16 { 2 } else { 1 };
                let gw = 5 * scale;
                let gh = 7 * scale;
                let ox = x0 + cell.saturating_sub(gw) / 2;
                let oy = y0 + cell.saturating_sub(gh) / 2;
                draw_glyph(&mut img, (b'0' + v) as char, ox, oy, scale, black);
            }
        }
    }

    let mut bytes = Vec::new();
    let dyn_img = DynamicImage::ImageRgba8(img);
    let _ = dyn_img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png);
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bingo_card_is_valid() {
        let p = generate_bingo(5, 424_242);
        assert_eq!(p.size, BINGO_SIZE);
        assert_eq!(p.cells.len(), 25);
        assert_eq!(p.seed, 424_242);
        assert!(validate_bingo(&p), "generated card must satisfy all rules");

        // Center cell is the free cell.
        assert_eq!(p.cells[2 * 5 + 2], 0);

        // Per column: 5 distinct numbers within the column's range.
        for (c, &(lo, hi)) in COLUMN_RANGES.iter().enumerate() {
            let mut seen = std::collections::HashSet::new();
            for r in 0..5 {
                if r == 2 && c == 2 {
                    continue;
                }
                let v = p.cells[r * 5 + c];
                assert!(
                    (lo..=hi).contains(&v),
                    "column {c} value {v} out of range {lo}..={hi}"
                );
                assert!(seen.insert(v), "duplicate {v} in column {c}");
            }
        }
    }

    #[test]
    fn test_bingo_is_deterministic_and_cached() {
        let a = generate_bingo(5, 12_345);
        let b = generate_bingo(5, 12_345);
        assert_eq!(a, b, "same seed must give the same card");
        let c = generate_bingo_cached(5, 12_345);
        assert_eq!(a, c, "cached generation must match direct generation");
        let d = generate_bingo(5, 12_346);
        assert_ne!(a.cells, d.cells, "different seed must give a different card");
        assert!(validate_bingo(&d));
    }

    #[test]
    fn test_bingo_lines_fit_printer_width() {
        let p = generate_bingo(5, 987_654);
        let lines = render_bingo_lines(&p, false);
        assert_eq!(lines.len(), 6, "header + 5 rows");
        let header = &lines[0];
        for letter in COLUMN_LETTERS {
            assert!(header.contains(letter), "header must contain {letter}");
        }
        // The free center cell renders as VRIJ in the middle row.
        assert!(lines[3].contains("VRIJ"), "row 3 must show VRIJ: {:?}", lines[3]);
        for line in &lines {
            assert!(
                line.chars().count() <= 44,
                "line too wide for the 44-column paper: {line:?}"
            );
        }
        // show_solution is ignored: identical output.
        assert_eq!(lines, render_bingo_lines(&p, true));
    }

    #[test]
    fn test_bingo_png_decodes() {
        let p = generate_bingo(5, 31_337);
        let png = render_bingo_png(&p, 13);
        assert!(image::load_from_memory(&png).is_ok());
        let png_big = render_bingo_png(&p, 24);
        assert!(image::load_from_memory(&png_big).is_ok());
    }
}
