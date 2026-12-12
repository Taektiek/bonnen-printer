use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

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

    /// Approximate fraction of cells kept as initial clues.
    fn target_clue_ratio(self) -> f32 {
        match self {
            Self::Easy => 0.45,
            Self::Medium => 0.32,
            Self::Hard => 0.22,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuguruPuzzle {
    pub size: usize,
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

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0xD1B5_4A32_D192_ED03))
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

/// Partition an `n x n` grid into connected polyomino cages of size 1..=5.
fn generate_cages(n: usize, rng: &mut Rng) -> (Vec<usize>, Vec<usize>) {
    let total = n * n;
    let mut cages = vec![usize::MAX; total];
    let mut cage_sizes = Vec::new();
    let mut order: Vec<usize> = (0..total).collect();
    rng.shuffle(&mut order);

    for start in order {
        if cages[start] != usize::MAX {
            continue;
        }
        let cage_id = cage_sizes.len();
        // Prefer cages of size 3..=5
        let target_size = 3 + (rng.next_u64() as usize % 3); // 3, 4, or 5
        let mut members = vec![start];
        cages[start] = cage_id;

        while members.len() < target_size {
            let mut candidates = Vec::new();
            for &cell in &members {
                let r = cell / n;
                let c = cell % n;
                for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                    let nr = r as isize + dr;
                    let nc = c as isize + dc;
                    if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                        let ni = nr as usize * n + nc as usize;
                        if cages[ni] == usize::MAX && !candidates.contains(&ni) {
                            candidates.push(ni);
                        }
                    }
                }
            }
            if candidates.is_empty() {
                break;
            }
            let pick = candidates[(rng.next_u64() as usize) % candidates.len()];
            cages[pick] = cage_id;
            members.push(pick);
        }
        cage_sizes.push(members.len());
    }

    // Merge isolated size-1 cages into a neighboring cage of size < 5 if possible
    for idx in 0..total {
        let cid = cages[idx];
        if cage_sizes[cid] == 1 {
            let r = idx / n;
            let c = idx % n;
            for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                    let ncid = cages[nr as usize * n + nc as usize];
                    if ncid != cid && cage_sizes[ncid] < 5 {
                        cages[idx] = ncid;
                        cage_sizes[ncid] += 1;
                        cage_sizes[cid] = 0;
                        break;
                    }
                }
            }
        }
    }

    (cages, cage_sizes)
}

fn is_valid_suguru(
    n: usize,
    cages: &[usize],
    cage_members: &[Vec<usize>],
    board: &[u8],
    idx: usize,
    val: u8,
) -> bool {
    let cid = cages[idx];
    for &m in &cage_members[cid] {
        if m != idx && board[m] == val {
            return false;
        }
    }
    let r = (idx / n) as isize;
    let c = (idx % n) as isize;
    // 8-neighbor rule (orthogonal + diagonal)
    for dr in -1..=1 {
        for dc in -1..=1 {
            if dr == 0 && dc == 0 {
                continue;
            }
            let nr = r + dr;
            let nc = c + dc;
            if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                if board[nr as usize * n + nc as usize] == val {
                    return false;
                }
            }
        }
    }
    true
}

fn fill_suguru(
    n: usize,
    cages: &[usize],
    cage_sizes: &[usize],
    cage_members: &[Vec<usize>],
    board: &mut [u8],
    rng: &mut Rng,
) -> bool {
    // Pick empty cell with smallest cage / fewest options
    let mut best: Option<(usize, Vec<u8>)> = None;
    for idx in 0..(n * n) {
        if board[idx] == 0 {
            let max_v = cage_sizes[cages[idx]] as u8;
            let mut opts = Vec::new();
            for v in 1..=max_v {
                if is_valid_suguru(n, cages, cage_members, board, idx, v) {
                    opts.push(v);
                }
            }
            if opts.is_empty() {
                return false;
            }
            if best.is_none() || opts.len() < best.as_ref().unwrap().1.len() {
                best = Some((idx, opts));
                if best.as_ref().unwrap().1.len() == 1 {
                    break;
                }
            }
        }
    }

    let Some((idx, mut opts)) = best else {
        return true;
    };

    rng.shuffle(&mut opts);
    for v in opts {
        board[idx] = v;
        if fill_suguru(n, cages, cage_sizes, cage_members, board, rng) {
            return true;
        }
        board[idx] = 0;
    }
    false
}

pub fn count_suguru_solutions(
    n: usize,
    cages: &[usize],
    cage_sizes: &[usize],
    cage_members: &[Vec<usize>],
    board: &mut [u8],
    limit: usize,
) -> usize {
    let mut best: Option<(usize, u8, u8)> = None;
    for idx in 0..(n * n) {
        if board[idx] == 0 {
            let max_v = cage_sizes[cages[idx]] as u8;
            let mut mask = 0u8;
            let mut cnt = 0u8;
            for v in 1..=max_v {
                if is_valid_suguru(n, cages, cage_members, board, idx, v) {
                    mask |= 1 << v;
                    cnt += 1;
                }
            }
            if cnt == 0 {
                return 0;
            }
            if best.is_none() || cnt < best.unwrap().2 {
                best = Some((idx, mask, cnt));
                if cnt == 1 {
                    break;
                }
            }
        }
    }

    let Some((idx, mask, _)) = best else {
        return 1;
    };

    let mut total = 0;
    for v in 1..=5u8 {
        if (mask & (1 << v)) != 0 {
            board[idx] = v;
            total += count_suguru_solutions(n, cages, cage_sizes, cage_members, board, limit - total);
            board[idx] = 0;
            if total >= limit {
                return total;
            }
        }
    }
    total
}

static SUGURU_CACHE: OnceLock<Mutex<HashMap<(usize, SuguruDifficulty, u64), SuguruPuzzle>>> =
    OnceLock::new();

pub fn generate_suguru_cached(
    size: usize,
    difficulty: SuguruDifficulty,
    seed: u64,
) -> SuguruPuzzle {
    let n = size.clamp(5, 7);
    let cache = SUGURU_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(p) = guard.get(&(n, difficulty, seed)) {
            return p.clone();
        }
    }
    let p = generate_suguru(n, difficulty, seed);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert((n, difficulty, seed), p.clone());
    }
    p
}

/// Generate a valid Suguru (Tectonic) puzzle with a guaranteed unique solution.
pub fn generate_suguru(size: usize, difficulty: SuguruDifficulty, seed: u64) -> SuguruPuzzle {
    let n = size.clamp(5, 7);
    let mut rng = Rng::new(seed);

    let (cages, cage_sizes, cage_members, solution) = loop {
        let (cages, cage_sizes) = generate_cages(n, &mut rng);
        let mut cage_members = vec![Vec::new(); cage_sizes.len()];
        for (idx, &cid) in cages.iter().enumerate() {
            cage_members[cid].push(idx);
        }
        let mut sol = vec![0u8; n * n];
        if fill_suguru(n, &cages, &cage_sizes, &cage_members, &mut sol, &mut rng) {
            break (cages, cage_sizes, cage_members, sol);
        }
    };

    let mut puzzle = solution.clone();
    let mut order: Vec<usize> = (0..(n * n)).collect();
    rng.shuffle(&mut order);

    let target_clues = ((n * n) as f32 * difficulty.target_clue_ratio()).round() as usize;
    let mut clues = n * n;

    for idx in order {
        if clues <= target_clues {
            break;
        }
        let backup = puzzle[idx];
        puzzle[idx] = 0;
        let mut test = puzzle.clone();
        if count_suguru_solutions(n, &cages, &cage_sizes, &cage_members, &mut test, 2) == 1 {
            clues -= 1;
        } else {
            puzzle[idx] = backup;
        }
    }

    SuguruPuzzle {
        size: n,
        cages,
        cage_sizes,
        puzzle,
        solution,
        difficulty,
        seed,
        clue_count: clues,
    }
}

/// Render a Suguru grid PNG with thick 3px cage borders and thin 1px internal cell lines.
pub fn render_suguru_png(p: &SuguruPuzzle, show_solution: bool, cell_px: u32) -> Vec<u8> {
    let n = p.size as u32;
    let pad = 2u32;
    let total = n * cell_px + pad * 2 + 1;
    let mut img = RgbaImage::from_pixel(total, total, Rgba([255, 255, 255, 255]));
    let black = Rgba([0, 0, 0, 255]);

    let draw_rect = |img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32| {
        for y in y0..=y1.min(total - 1) {
            for x in x0..=x1.min(total - 1) {
                img.put_pixel(x, y, black);
            }
        }
    };

    // Draw outer thick frame
    let o0 = pad;
    let o1 = pad + n * cell_px;
    draw_rect(&mut img, o0, o0, o1, o0 + 2);
    draw_rect(&mut img, o0, o1 - 2, o1, o1);
    draw_rect(&mut img, o0, o0, o0 + 2, o1);
    draw_rect(&mut img, o1 - 2, o0, o1, o1);

    // Draw internal edges (thick 3px if different cage, thin dotted 1px if same cage)
    for r in 0..p.size {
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
                        if y < total && ex < total {
                            img.put_pixel(ex, y, black);
                        }
                    }
                }
            }
            // Bottom edge
            if r + 1 < p.size {
                let ncid = p.cages[(r + 1) * p.size + c];
                let ey = y0 + cell_px;
                if ncid != cid {
                    draw_rect(&mut img, x0, ey.saturating_sub(1), x0 + cell_px, ey + 1);
                } else {
                    for x in (x0..=(x0 + cell_px)).step_by(2) {
                        if x < total && ey < total {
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

    for r in 0..p.size {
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
