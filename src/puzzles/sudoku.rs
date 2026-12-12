use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::document::model::{
    DividerBlock, DividerStyle, Document, DocumentBlock, ImageBlock, TextAlign, TextBlock,
    TextStyle,
};
use crate::protocol::commands::FontKind;
use crate::protocol::graphics::{DitherAlgorithm, GraphicsDensity, ImageProcessOptions};
use crate::simulator::font5x7::glyph_columns_msb_top;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SudokuDifficulty {
    Easy,
    #[default]
    Medium,
    Hard,
    Expert,
}

impl SudokuDifficulty {
    pub const ALL: [SudokuDifficulty; 4] = [Self::Easy, Self::Medium, Self::Hard, Self::Expert];

    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Easy => "Makkelijk",
            Self::Medium => "Gemiddeld",
            Self::Hard => "Moeilijk",
            Self::Expert => "Expert",
        }
    }

    pub fn target_clues(self) -> usize {
        match self {
            Self::Easy => 42,
            Self::Medium => 34,
            Self::Hard => 27,
            Self::Expert => 23,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SudokuPuzzle {
    pub puzzle: [[u8; 9]; 9],
    pub solution: [[u8; 9]; 9],
    pub difficulty: SudokuDifficulty,
    pub seed: u64,
    pub clue_count: usize,
}

/// Fast deterministic SplitMix64 PRNG (zero external dependencies).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            slice.swap(i, j);
        }
    }
}

fn is_valid(board: &[[u8; 9]; 9], r: usize, c: usize, val: u8) -> bool {
    for i in 0..9 {
        if board[r][i] == val || board[i][c] == val {
            return false;
        }
    }
    let br = (r / 3) * 3;
    let bc = (c / 3) * 3;
    for dr in 0..3 {
        for dc in 0..3 {
            if board[br + dr][bc + dc] == val {
                return false;
            }
        }
    }
    true
}

fn fill_board(board: &mut [[u8; 9]; 9], rng: &mut Rng) -> bool {
    // Find first empty cell
    let mut empty = None;
    'outer: for r in 0..9 {
        for c in 0..9 {
            if board[r][c] == 0 {
                empty = Some((r, c));
                break 'outer;
            }
        }
    }
    let Some((r, c)) = empty else {
        return true;
    };

    let mut digits = [1u8, 2, 3, 4, 5, 6, 7, 8, 9];
    rng.shuffle(&mut digits);
    for d in digits {
        if is_valid(board, r, c, d) {
            board[r][c] = d;
            if fill_board(board, rng) {
                return true;
            }
            board[r][c] = 0;
        }
    }
    false
}

/// Count solutions up to `limit` using minimum-remaining-values (MRV) heuristic for speed.
pub fn count_solutions(board: &mut [[u8; 9]; 9], limit: usize) -> usize {
    let mut best: Option<(usize, usize, u16, u32)> = None;

    for r in 0..9 {
        for c in 0..9 {
            if board[r][c] == 0 {
                let mut mask = 0u16;
                let mut count = 0u32;
                for d in 1..=9u8 {
                    if is_valid(board, r, c, d) {
                        mask |= 1 << d;
                        count += 1;
                    }
                }
                if count == 0 {
                    return 0;
                }
                if best.is_none() || count < best.unwrap().3 {
                    best = Some((r, c, mask, count));
                    if count == 1 {
                        break;
                    }
                }
            }
        }
        if let Some((_, _, _, 1)) = best {
            break;
        }
    }

    let Some((r, c, mask, _)) = best else {
        return 1;
    };

    let mut total = 0;
    for d in 1..=9u8 {
        if (mask & (1 << d)) != 0 {
            board[r][c] = d;
            total += count_solutions(board, limit - total);
            board[r][c] = 0;
            if total >= limit {
                return total;
            }
        }
    }
    total
}

static SUDOKU_CACHE: OnceLock<Mutex<HashMap<(SudokuDifficulty, u64), SudokuPuzzle>>> =
    OnceLock::new();

/// Generate a fresh pseudo-random seed from wall-clock time + salt.
pub fn next_random_seed(salt: u64) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678);
    (nanos ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)) % 1_000_000
}

/// Cached version of `generate_sudoku` so repeated compiles with the same seed are instant.
pub fn generate_sudoku_cached(difficulty: SudokuDifficulty, seed: u64) -> SudokuPuzzle {
    let cache = SUDOKU_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(p) = guard.get(&(difficulty, seed)) {
            return p.clone();
        }
    }
    let puzzle = generate_sudoku(difficulty, seed);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert((difficulty, seed), puzzle.clone());
    }
    puzzle
}

/// Generate a valid 9×9 Sudoku with a guaranteed unique solution.
pub fn generate_sudoku(difficulty: SudokuDifficulty, seed: u64) -> SudokuPuzzle {
    let mut rng = Rng::new(seed);
    let mut solution = [[0u8; 9]; 9];
    fill_board(&mut solution, &mut rng);

    let mut puzzle = solution;
    let mut positions: Vec<(usize, usize)> = (0..9)
        .flat_map(|r| (0..9).map(move |c| (r, c)))
        .collect();
    rng.shuffle(&mut positions);

    let target = difficulty.target_clues();
    let mut clues = 81usize;

    for (r, c) in positions {
        if clues <= target {
            break;
        }
        let backup = puzzle[r][c];
        puzzle[r][c] = 0;
        let mut test = puzzle;
        if count_solutions(&mut test, 2) == 1 {
            clues -= 1;
        } else {
            puzzle[r][c] = backup;
        }
    }

    SudokuPuzzle {
        puzzle,
        solution,
        difficulty,
        seed,
        clue_count: clues,
    }
}

/// Render a crisp high-contrast 9×9 Sudoku grid PNG tailored for 9-pin dot-matrix printing.
pub fn render_sudoku_png(grid: &[[u8; 9]; 9], cell_px: u32) -> Vec<u8> {
    // 9 cells + 4 thick borders (3px) + 6 thin borders (1px)
    let thick = 3u32;
    let thin = 1u32;
    let total = 9 * cell_px + 4 * thick + 6 * thin;

    let mut img = RgbaImage::from_pixel(total, total, Rgba([255, 255, 255, 255]));
    let black = Rgba([0, 0, 0, 255]);

    // Precompute cell origin coordinates
    let mut pos = [0u32; 9];
    let mut cur = thick;
    for i in 0..9 {
        pos[i] = cur;
        cur += cell_px + if (i + 1) % 3 == 0 { thick } else { thin };
    }

    // Draw horizontal & vertical grid lines
    let mut line_pos = 0u32;
    for i in 0..=9 {
        let thickness = if i % 3 == 0 { thick } else { thin };
        for t in 0..thickness {
            let coord = line_pos + t;
            if coord < total {
                for k in 0..total {
                    img.put_pixel(k, coord, black);
                    img.put_pixel(coord, k, black);
                }
            }
        }
        line_pos += thickness + cell_px;
    }

    // Draw digits centered in each cell using crisp scaled 5x7 dot-matrix glyphs
    let scale = if cell_px >= 19 { 2u32 } else { 1u32 };
    let glyph_w = 5 * scale;
    let glyph_h = 7 * scale;

    for r in 0..9 {
        for c in 0..9 {
            let val = grid[r][c];
            if !(1..=9).contains(&val) {
                continue;
            }
            let ch = (b'0' + val) as char;
            let cols = glyph_columns_msb_top(ch);
            let ox = pos[c] + (cell_px.saturating_sub(glyph_w)) / 2;
            let oy = pos[r] + (cell_px.saturating_sub(glyph_h)) / 2;

            for (ci, &col_byte) in cols.iter().enumerate() {
                for row in 0..7 {
                    if (col_byte & (1 << (7 - row))) != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let px = ox + ci as u32 * scale + dx;
                                let py = oy + row as u32 * scale + dy;
                                if px < total && py < total {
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

/// Build a printable Star SP300 `Document` containing the Sudoku puzzle (and optional solution).
pub fn build_sudoku_document(
    puzzle: &SudokuPuzzle,
    title: &str,
    include_solution: bool,
) -> Document {
    let header = if title.trim().is_empty() {
        "SUDOKU".to_string()
    } else {
        title.trim().to_string()
    };

    let puzzle_png = render_sudoku_png(&puzzle.puzzle, 19);
    let mut puzzle_img = ImageBlock::from_bytes("sudoku.png", &puzzle_png)
        .expect("generated sudoku PNG is valid");
    puzzle_img.options = ImageProcessOptions {
        density: GraphicsDensity::Single,
        dither: DitherAlgorithm::Threshold,
        width_dots: 189,
        brightness: 0,
        contrast: 0,
        threshold: 128,
        invert: false,
        align: TextAlign::Center,
        unidirectional: true,
    };

    let mut blocks = vec![
        DocumentBlock::Text(TextBlock {
            text: header,
            align: TextAlign::Center,
            style: TextStyle {
                double_width: true,
                emphasized: true,
                ..Default::default()
            },
            ..Default::default()
        }),
        DocumentBlock::Text(TextBlock {
            text: format!(
                "{} | {} cijfers | #{}",
                puzzle.difficulty.label_nl(),
                puzzle.clue_count,
                puzzle.seed % 100_000
            ),
            align: TextAlign::Center,
            font: FontKind::Font5x9TwoPulse,
            ..Default::default()
        }),
        DocumentBlock::Image(puzzle_img),
    ];

    if include_solution {
        let sol_png = render_sudoku_png(&puzzle.solution, 13);
        let mut sol_img = ImageBlock::from_bytes("sudoku-oplossing.png", &sol_png)
            .expect("generated solution PNG is valid");
        sol_img.options = ImageProcessOptions {
            density: GraphicsDensity::Single,
            dither: DitherAlgorithm::Threshold,
            width_dots: 135,
            brightness: 0,
            contrast: 0,
            threshold: 128,
            invert: false,
            align: TextAlign::Center,
            unidirectional: true,
        };

        blocks.push(DocumentBlock::Feed { lines: 2 });
        blocks.push(DocumentBlock::Divider(DividerBlock {
            style: DividerStyle::Dashed,
            emphasized: false,
        }));
        blocks.push(DocumentBlock::Text(TextBlock {
            text: "OPLOSSING".into(),
            align: TextAlign::Center,
            font: FontKind::Font5x9TwoPulse,
            style: TextStyle {
                emphasized: true,
                ..Default::default()
            },
            ..Default::default()
        }));
        blocks.push(DocumentBlock::Image(sol_img));
    }

    Document {
        title: format!("Sudoku ({})", puzzle.difficulty.label_nl()),
        blocks,
        ..Default::default()
    }
}
