//! Suguru (Tectonic) puzzle adapter. Generation is delegated to the adapted
//! tectonic-rs pipeline (`super::tectonic`), which scales efficiently to tall
//! rectangular boards — so we print tall, narrow Sugurus that use the receipt's
//! length instead of its width. Rendering stays local (bitmap PNG).

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

use super::tectonic::band;
use super::tectonic::deductive::deductive_solve;
use super::tectonic::exact;
use super::tectonic::large::LargeConfig;
use super::tectonic::model::Board;
use super::tectonic::patchgen::generate_patches;
use super::tectonic::tall::{generate_tall, TallConfig};
use crate::simulator::font5x7::glyph_columns_msb_top;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SuguruDifficulty {
    Easy,
    #[default]
    Medium,
    Hard,
}

impl SuguruDifficulty {
    pub const ALL: [SuguruDifficulty; 3] = [Self::Easy, Self::Medium, Self::Hard];

    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Easy => "Makkelijk",
            Self::Medium => "Gemiddeld",
            Self::Hard => "Moeilijk",
        }
    }

    /// Deductive tier budget passed to the carving pipeline.
    fn max_tier(self) -> u8 {
        match self {
            Self::Easy => 2,
            Self::Medium => 3,
            Self::Hard => 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuguruPuzzle {
    /// Grid width in cells (always even, 6..=8).
    pub size: usize,
    /// Grid height in cells (tall: 4x the width).
    pub height: usize,
    /// Cage ID for each cell `[r * size + c]`.
    pub cages: Vec<usize>,
    /// Size (1..=5) of each cage.
    pub cage_sizes: Vec<usize>,
    /// Initial clues (`0` = blank, `1..=5` = clue).
    pub puzzle: Vec<u8>,
    /// Full unique solution (`1..=5`).
    pub solution: Vec<u8>,
    pub difficulty: SuguruDifficulty,
    pub seed: u64,
    pub clue_count: usize,
}

/// Map the UI `size` (a manually entered height) to a tall rectangular board:
/// width is always 8, height is `size` clamped to an even number in 8..=512
/// (default 24 when `size == 0`). Even dimensions are required by the
/// constructive layout in the tectonic pipeline.
fn dims(size: usize) -> (usize, usize) {
    let h = if size == 0 { 24 } else { size };
    let h = (h.clamp(8, 512) / 2) * 2;
    (8, h)
}

fn to_board(p: &SuguruPuzzle) -> Board {
    Board::new(
        p.height,
        p.size,
        p.cages.iter().map(|&c| c as u32).collect(),
    )
}

/// Generate a valid Suguru (Tectonic) puzzle with a unique solution, using the
/// new tectonic-rs `tall` pipeline (organic diverse-size region partitioning +
/// witness-anchored beam frontier DP + parallel carving + exact DP uniqueness
/// verification) for tall boards (height >= 12), and `patchgen` for smaller ones.
pub fn generate_suguru(size: usize, difficulty: SuguruDifficulty, seed: u64) -> SuguruPuzzle {
    let (w, h) = dims(size);
    let p = if h.min(w) <= band::MAX_DP_WIDTH && h.max(w) >= 12 {
        let tcfg = TallConfig {
            max_tier: difficulty.max_tier(),
            ..Default::default()
        };
        generate_tall(h, w, seed, &tcfg)
    } else {
        let cfg = LargeConfig {
            max_tier: difficulty.max_tier(),
            exact_verify: false,
            ..Default::default()
        };
        generate_patches(h, w, seed, &cfg)
    }
    .unwrap_or_else(|e| panic!("tectonic generation failed for {w}x{h} seed {seed}: {e}"));
    let b = &p.board;
    SuguruPuzzle {
        size: w,
        height: h,
        cages: b.region.iter().map(|&r| r as usize).collect(),
        cage_sizes: b.region_size.iter().map(|&s| s as usize).collect(),
        puzzle: p.clues.iter().map(|c| c.unwrap_or(0)).collect(),
        solution: p.solution.clone(),
        difficulty,
        seed,
        clue_count: p.clue_count(),
    }
}

static SUGURU_CACHE: OnceLock<Mutex<HashMap<(usize, usize, SuguruDifficulty, u64), SuguruPuzzle>>> =
    OnceLock::new();

pub fn generate_suguru_cached(
    size: usize,
    difficulty: SuguruDifficulty,
    seed: u64,
) -> SuguruPuzzle {
    let (w, h) = dims(size);
    let cache = SUGURU_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(p) = guard.get(&(w, h, difficulty, seed)) {
            return p.clone();
        }
    }
    let p = generate_suguru(size, difficulty, seed);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert((w, h, difficulty, seed), p.clone());
    }
    p
}

/// Check the stored solution against all Suguru rules and the clues.
pub fn validate_suguru(p: &SuguruPuzzle) -> bool {
    let board = to_board(p);
    if !board.is_valid_solution(&p.solution) {
        return false;
    }
    p.puzzle
        .iter()
        .zip(p.solution.iter())
        .all(|(&clue, &sol)| clue == 0 || clue == sol)
}

/// Exact uniqueness check: count solutions of the clue grid up to `limit`.
pub fn count_suguru_solutions(p: &SuguruPuzzle, limit: usize) -> usize {
    let board = to_board(p);
    let clues: Vec<Option<u8>> = p
        .puzzle
        .iter()
        .map(|&v| if v == 0 { None } else { Some(v) })
        .collect();
    exact::solve(&board, &clues, limit).count
}

/// The carved puzzle must be fully solvable by sound deductive rules alone
/// (this is what guarantees uniqueness in the large pipeline).
pub fn deductively_solvable(p: &SuguruPuzzle) -> bool {
    let board = to_board(p);
    let clues: Vec<Option<u8>> = p
        .puzzle
        .iter()
        .map(|&v| if v == 0 { None } else { Some(v) })
        .collect();
    let st = deductive_solve(&board, &clues, 4);
    st.solved && !st.contradiction
}

/// Render a Suguru grid PNG (rectangular: `size` wide x `height` tall) with
/// thick 3px cage borders and thin 1px internal cell lines.
pub fn render_suguru_png(p: &SuguruPuzzle, show_solution: bool, cell_px: u32) -> Vec<u8> {
    let w = p.size as u32;
    let h = p.height as u32;
    let pad = 2u32;
    let total_w = w * cell_px + pad * 2 + 1;
    let total_h = h * cell_px + pad * 2 + 1;
    let mut img = RgbaImage::from_pixel(total_w, total_h, Rgba([255, 255, 255, 255]));
    let black = Rgba([0, 0, 0, 255]);

    let draw_rect = |img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32| {
        for y in y0..=y1.min(total_h - 1) {
            for x in x0..=x1.min(total_w - 1) {
                img.put_pixel(x, y, black);
            }
        }
    };

    // Draw outer thick frame
    let o0 = pad;
    let o1x = pad + w * cell_px;
    let o1y = pad + h * cell_px;
    draw_rect(&mut img, o0, o0, o1x, o0 + 2);
    draw_rect(&mut img, o0, o1y - 2, o1x, o1y);
    draw_rect(&mut img, o0, o0, o0 + 2, o1y);
    draw_rect(&mut img, o1x - 2, o0, o1x, o1y);

    // Draw internal edges (thick 3px if different cage, thin dotted 1px if same cage)
    for r in 0..p.height {
        for c in 0..p.size {
            let cid = p.cages[r * p.size + c];
            let x0 = pad + c as u32 * cell_px;
            let y0 = pad + r as u32 * cell_px;

            // Right edge
            if c + 1 < p.size {
                let ncid = p.cages[r * p.size + (c + 1)];
                let ex = x0 + cell_px;
                if ncid != cid {
                    draw_rect(&mut img, ex.saturating_sub(1), y0, ex + 1, y0 + cell_px);
                } else {
                    for y in (y0..=(y0 + cell_px)).step_by(2) {
                        if y < total_h && ex < total_w {
                            img.put_pixel(ex, y, black);
                        }
                    }
                }
            }
            // Bottom edge
            if r + 1 < p.height {
                let ncid = p.cages[(r + 1) * p.size + c];
                let ey = y0 + cell_px;
                if ncid != cid {
                    draw_rect(&mut img, x0, ey.saturating_sub(1), x0 + cell_px, ey + 1);
                } else {
                    for x in (x0..=(x0 + cell_px)).step_by(2) {
                        if x < total_w && ey < total_h {
                            img.put_pixel(x, ey, black);
                        }
                    }
                }
            }
        }
    }

    // Draw digits
    let values = if show_solution { &p.solution } else { &p.puzzle };
    let scale = if cell_px >= 22 { 2u32 } else { 1u32 };
    let gw = 5 * scale;
    let gh = 7 * scale;

    for r in 0..p.height {
        for c in 0..p.size {
            let val = values[r * p.size + c];
            if !(1..=9).contains(&val) {
                continue;
            }
            let cols = glyph_columns_msb_top((b'0' + val) as char);
            let ox = pad + c as u32 * cell_px + (cell_px.saturating_sub(gw)) / 2;
            let oy = pad + r as u32 * cell_px + (cell_px.saturating_sub(gh)) / 2;
            for (ci, &col_byte) in cols.iter().enumerate() {
                for row in 0..7 {
                    if (col_byte & (1 << (7 - row))) != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let px = ox + ci as u32 * scale + dx;
                                let py = oy + row as u32 * scale + dy;
                                if px < total_w && py < total_h {
                                    img.put_pixel(px, py, black);
                                }
                            }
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
