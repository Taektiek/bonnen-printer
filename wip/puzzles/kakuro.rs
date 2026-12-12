//! Kakuro: fill every maximal run of white cells with distinct digits 1..=9
//! so that each run sums to the clue shown on its first cell (across clue in
//! the bottom-right corner, down clue in the top-left corner of that cell).

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use super::rng::Rng;
use crate::simulator::font5x7::glyph_columns_msb_top;

const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KakuroPuzzle {
    pub size: usize,
    /// `true` = blocked (black) cell, row-major `[r * size + c]`.
    pub blocked: Vec<bool>,
    /// Across-run sum per cell; `0` = no clue. Set on the leftmost cell of each horizontal run.
    pub across: Vec<u16>,
    /// Down-run sum per cell; `0` = no clue. Set on the topmost cell of each vertical run.
    pub down: Vec<u16>,
    /// Solution digit per cell (`1..=9` on white cells, `0` on blocked cells).
    pub solution: Vec<u8>,
    pub seed: u64,
}

static CACHE: OnceLock<Mutex<HashMap<(usize, u64), KakuroPuzzle>>> = OnceLock::new();

pub fn generate_kakuro_cached(size: usize, seed: u64) -> KakuroPuzzle {
    let n = size.clamp(7, 9);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(p) = g.get(&(n, seed)) {
            return p.clone();
        }
    }
    let p = generate_kakuro(n, seed);
    if let Ok(mut g) = cache.lock() {
        if g.len() > 64 {
            g.clear();
        }
        g.insert((n, seed), p.clone());
    }
    p
}

/// Maximal white runs of the pattern, in both directions.
struct Runs {
    /// Horizontal runs, each a list of cell indices (left to right).
    h: Vec<Vec<usize>>,
    /// Vertical runs, each a list of cell indices (top to bottom).
    v: Vec<Vec<usize>>,
    /// Cell -> horizontal run index (`usize::MAX` for blocked cells).
    cell_h: Vec<usize>,
    /// Cell -> vertical run index (`usize::MAX` for blocked cells).
    cell_v: Vec<usize>,
    /// All white (unblocked) cell indices.
    white: Vec<usize>,
}

fn build_runs(n: usize, blocked: &[bool]) -> Runs {
    let mut h: Vec<Vec<usize>> = Vec::new();
    let mut v: Vec<Vec<usize>> = Vec::new();
    let mut cell_h = vec![usize::MAX; n * n];
    let mut cell_v = vec![usize::MAX; n * n];

    for r in 0..n {
        let mut c = 0;
        while c < n {
            if blocked[r * n + c] {
                c += 1;
                continue;
            }
            let start = c;
            while c < n && !blocked[r * n + c] {
                c += 1;
            }
            let id = h.len();
            for cc in start..c {
                cell_h[r * n + cc] = id;
            }
            h.push((start..c).map(|cc| r * n + cc).collect());
        }
    }
    for c in 0..n {
        let mut r = 0;
        while r < n {
            if blocked[r * n + c] {
                r += 1;
                continue;
            }
            let start = r;
            while r < n && !blocked[r * n + c] {
                r += 1;
            }
            let id = v.len();
            for rr in start..r {
                cell_v[rr * n + c] = id;
            }
            v.push((start..r).map(|rr| rr * n + c).collect());
        }
    }
    let white: Vec<usize> = (0..n * n).filter(|&i| !blocked[i]).collect();
    Runs { h, v, cell_h, cell_v, white }
}

/// Sum feasibility for one run: after placing digit `d`, `left - 1` cells remain
/// unassigned and must contribute between the min and max sum of that many
/// distinct digits from 1..=9.
fn sum_ok(target: u16, assigned: u32, left: usize, d: u8) -> bool {
    if target == 0 {
        return true; // unconstrained run (bare pattern solve)
    }
    let a = assigned + d as u32;
    let rem = left - 1;
    let min_rem = (rem * (rem + 1) / 2) as u32;
    let max_rem = (rem * (19 - rem) / 2) as u32;
    a + min_rem <= target as u32 && target as u32 <= a + max_rem
}

/// Backtracking solver / solution counter with MRV cell selection.
struct Solver<'a> {
    runs: &'a Runs,
    /// Target sum per horizontal run (`0` = unconstrained).
    th: &'a [u16],
    /// Target sum per vertical run (`0` = unconstrained).
    tv: &'a [u16],
    h_used: Vec<u16>,
    v_used: Vec<u16>,
    h_sum: Vec<u32>,
    v_sum: Vec<u32>,
    h_left: Vec<usize>,
    v_left: Vec<usize>,
    limit: usize,
    rng: Option<&'a mut Rng>,
}

impl<'a> Solver<'a> {
    fn new(
        runs: &'a Runs,
        th: &'a [u16],
        tv: &'a [u16],
        limit: usize,
        rng: Option<&'a mut Rng>,
    ) -> Self {
        Self {
            runs,
            th,
            tv,
            h_used: vec![0; runs.h.len()],
            v_used: vec![0; runs.v.len()],
            h_sum: vec![0; runs.h.len()],
            v_sum: vec![0; runs.v.len()],
            h_left: runs.h.iter().map(|r| r.len()).collect(),
            v_left: runs.v.iter().map(|r| r.len()).collect(),
            limit,
            rng,
        }
    }

    /// Candidate digit mask for a white cell.
    fn mask(&self, idx: usize) -> u16 {
        let hr = self.runs.cell_h[idx];
        let vr = self.runs.cell_v[idx];
        let mut m = 0u16;
        for d in 1..=9u16 {
            if self.h_used[hr] & (1 << d) != 0 {
                continue;
            }
            if self.v_used[vr] & (1 << d) != 0 {
                continue;
            }
            if !sum_ok(self.th[hr], self.h_sum[hr], self.h_left[hr], d as u8) {
                continue;
            }
            if !sum_ok(self.tv[vr], self.v_sum[vr], self.v_left[vr], d as u8) {
                continue;
            }
            m |= 1 << d;
        }
        m
    }

    /// Count solutions up to `limit`; on success with `limit == 1` the found
    /// assignment is left on `board`.
    fn bt(&mut self, board: &mut [u8], count: &mut usize) {
        if *count >= self.limit {
            return;
        }
        // Pick the unassigned white cell with the fewest candidates (MRV).
        let mut best: Option<(usize, u16)> = None;
        for &idx in &self.runs.white {
            if board[idx] != 0 {
                continue;
            }
            let m = self.mask(idx);
            if m == 0 {
                return;
            }
            if best.is_none() || m.count_ones() < best.unwrap().1.count_ones() {
                best = Some((idx, m));
                if m.count_ones() == 1 {
                    break;
                }
            }
        }
        let Some((idx, mask)) = best else {
            *count += 1;
            return;
        };
        let mut digits: Vec<u8> = (1..=9u8).filter(|d| mask & (1 << d) != 0).collect();
        if let Some(r) = self.rng.as_mut() {
            r.shuffle(&mut digits);
        }
        let hr = self.runs.cell_h[idx];
        let vr = self.runs.cell_v[idx];
        for d in digits {
            board[idx] = d;
            self.h_used[hr] |= 1 << d;
            self.v_used[vr] |= 1 << d;
            self.h_sum[hr] += d as u32;
            self.v_sum[vr] += d as u32;
            self.h_left[hr] -= 1;
            self.v_left[vr] -= 1;
            self.bt(board, count);
            self.h_used[hr] &= !(1 << d);
            self.v_used[vr] &= !(1 << d);
            self.h_sum[hr] -= d as u32;
            self.v_sum[vr] -= d as u32;
            self.h_left[hr] += 1;
            self.v_left[vr] += 1;
            board[idx] = 0;
            if *count >= self.limit {
                return;
            }
        }
    }
}

/// Count solutions of the puzzle (pattern + clues) up to `limit`.
pub fn count_kakuro_solutions(p: &KakuroPuzzle, limit: usize) -> usize {
    let n = p.size;
    let runs = build_runs(n, &p.blocked);
    let th: Vec<u16> = runs.h.iter().map(|run| p.across[run[0]]).collect();
    let tv: Vec<u16> = runs.v.iter().map(|run| p.down[run[0]]).collect();
    let mut board = vec![0u8; n * n];
    let mut solver = Solver::new(&runs, &th, &tv, limit, None);
    let mut count = 0;
    solver.bt(&mut board, &mut count);
    count
}

/// Derive the across/down clue of every run from its solved cells.
fn derive_clues(n: usize, runs: &Runs, solution: &[u8]) -> (Vec<u16>, Vec<u16>) {
    let mut across = vec![0u16; n * n];
    let mut down = vec![0u16; n * n];
    for run in &runs.h {
        let sum: u16 = run.iter().map(|&i| solution[i] as u16).sum();
        across[run[0]] = sum;
    }
    for run in &runs.v {
        let sum: u16 = run.iter().map(|&i| solution[i] as u16).sum();
        down[run[0]] = sum;
    }
    (across, down)
}

/// Generate a Kakuro puzzle with a guaranteed unique solution: random blocked
/// pattern (all white runs length >= 2), random valid fill, clues from that
/// fill, then keep only patterns whose clues admit exactly one solution.
pub fn generate_kakuro(size: usize, seed: u64) -> KakuroPuzzle {
    let n = size.clamp(7, 9);
    let mut rng = Rng::new(seed);

    loop {
        // Random blocked pattern with ~32..=45% black cells.
        let density = 32 + rng.gen_range(14);
        let mut blocked = vec![false; n * n];
        for cell in blocked.iter_mut() {
            *cell = rng.gen_range(100) < density;
        }
        // Need at least one black and one white cell, and every maximal white
        // run (horizontal AND vertical) must have length >= 2.
        if !blocked.iter().any(|&b| b) {
            continue;
        }
        let runs = build_runs(n, &blocked);
        if runs.h.is_empty()
            || runs.v.is_empty()
            || runs.h.iter().any(|r| r.len() < 2)
            || runs.v.iter().any(|r| r.len() < 2)
        {
            continue;
        }

        // Solve the bare pattern (no sum constraints) for one random fill.
        let zeros_h = vec![0u16; runs.h.len()];
        let zeros_v = vec![0u16; runs.v.len()];
        let mut solution = vec![0u8; n * n];
        let mut count = 0;
        {
            let mut solver = Solver::new(&runs, &zeros_h, &zeros_v, 1, Some(&mut rng));
            solver.bt(&mut solution, &mut count);
        }
        if count == 0 {
            continue;
        }

        let (across, down) = derive_clues(n, &runs, &solution);
        let p = KakuroPuzzle {
            size: n,
            blocked,
            across,
            down,
            solution,
            seed,
        };
        // Keep only if the clues pin down exactly one solution.
        if count_kakuro_solutions(&p, 2) == 1 {
            return p;
        }
    }
}

/// Validate a Kakuro puzzle against all rules: run lengths, digit range,
/// no repeated digit within a run, and clue cells matching the run sums.
pub fn validate_kakuro(p: &KakuroPuzzle) -> bool {
    let n = p.size;
    let total = n * n;
    if p.blocked.len() != total
        || p.across.len() != total
        || p.down.len() != total
        || p.solution.len() != total
    {
        return false;
    }
    let runs = build_runs(n, &p.blocked);
    if runs.h.iter().any(|r| r.len() < 2) || runs.v.iter().any(|r| r.len() < 2) {
        return false;
    }
    for i in 0..total {
        if p.blocked[i] {
            if p.solution[i] != 0 {
                return false;
            }
        } else if !(1..=9).contains(&p.solution[i]) {
            return false;
        }
    }
    for run in &runs.h {
        let sum: u16 = run.iter().map(|&i| p.solution[i] as u16).sum();
        let mut mask = 0u16;
        for (k, &cell) in run.iter().enumerate() {
            let d = p.solution[cell];
            if mask & (1 << d) != 0 {
                return false;
            }
            mask |= 1 << d;
            let expected = if k == 0 { sum } else { 0 };
            if p.across[cell] != expected {
                return false;
            }
        }
    }
    for run in &runs.v {
        let sum: u16 = run.iter().map(|&i| p.solution[i] as u16).sum();
        let mut mask = 0u16;
        for (k, &cell) in run.iter().enumerate() {
            let d = p.solution[cell];
            if mask & (1 << d) != 0 {
                return false;
            }
            mask |= 1 << d;
            let expected = if k == 0 { sum } else { 0 };
            if p.down[cell] != expected {
                return false;
            }
        }
    }
    true
}

/// Draw a 1- or 2-digit number with its top-left corner at (`x`, `y`).
fn draw_number(img: &mut RgbaImage, x: u32, y: u32, value: u16, scale: u32) {
    let (w, h) = img.dimensions();
    let mut cx = x;
    for ch in value.to_string().chars() {
        let cols = glyph_columns_msb_top(ch);
        for (ci, &col_byte) in cols.iter().enumerate() {
            for row in 0..7u32 {
                if (col_byte & (1 << (7 - row))) != 0 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px = cx + ci as u32 * scale + dx;
                            let py = y + row * scale + dy;
                            if px < w && py < h {
                                img.put_pixel(px, py, BLACK);
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

/// Render the Kakuro grid: 1px grid lines, black blocked cells, a diagonal
/// slash plus corner clues in clue cells, and (in solution view) centered digits.
pub fn render_kakuro_png(p: &KakuroPuzzle, show_solution: bool, cell_px: u32) -> Vec<u8> {
    let n = p.size as u32;
    let pad = 2u32;
    let total = n * cell_px + pad * 2 + 1;
    let mut img = RgbaImage::from_pixel(total, total, WHITE);

    // 1px grid lines (including the outer border).
    for i in 0..=n {
        let pos = pad + i * cell_px;
        for k in 0..total {
            img.put_pixel(pos, k, BLACK);
            img.put_pixel(k, pos, BLACK);
        }
    }

    for r in 0..p.size {
        for c in 0..p.size {
            let idx = r * p.size + c;
            let x0 = pad + c as u32 * cell_px;
            let y0 = pad + r as u32 * cell_px;
            let x1 = x0 + cell_px; // right grid line
            let y1 = y0 + cell_px; // bottom grid line

            if p.blocked[idx] {
                // Solid black cell (interior only, grid lines stay visible).
                for y in (y0 + 1)..y1 {
                    for x in (x0 + 1)..x1 {
                        img.put_pixel(x, y, BLACK);
                    }
                }
                continue;
            }

            if show_solution {
                let scale = if cell_px >= 22 { 2u32 } else { 1u32 };
                let gw = 5 * scale;
                let gh = 7 * scale;
                let ox = x0 + (cell_px.saturating_sub(gw)) / 2;
                let oy = y0 + (cell_px.saturating_sub(gh)) / 2;
                draw_number(&mut img, ox, oy, p.solution[idx] as u16, scale);
                continue;
            }

            // Diagonal slash (top-right to bottom-left) in cells that carry a clue.
            if p.across[idx] != 0 || p.down[idx] != 0 {
                for t in 0..cell_px.saturating_sub(2) {
                    img.put_pixel(x1 - 1 - t, y0 + 1 + t, BLACK);
                }
            }
            // Down-sum at the top-left corner, across-sum at the bottom-right.
            if p.down[idx] != 0 {
                draw_number(&mut img, x0 + 1, y0 + 1, p.down[idx], 1);
            }
            if p.across[idx] != 0 {
                let w = if p.across[idx] >= 10 { 11u32 } else { 5u32 };
                let ox = x1.saturating_sub(w + 1);
                let oy = y1.saturating_sub(8);
                draw_number(&mut img, ox, oy, p.across[idx], 1);
            }
        }
    }

    let mut png_bytes = Vec::new();
    let dyn_img = DynamicImage::ImageRgba8(img);
    let _ = dyn_img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png);
    png_bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kakuro_is_valid_unique_and_renders() {
        for &size in &[7usize, 8, 9] {
            let p = generate_kakuro(size, 424_242 + size as u64 * 1_000);
            assert_eq!(p.size, size);
            assert!(validate_kakuro(&p), "generated kakuro must satisfy all rules");
            assert_eq!(
                count_kakuro_solutions(&p, 2),
                1,
                "generated kakuro must have a unique solution"
            );
            assert!(p.blocked.iter().any(|&b| b), "must have black cells");
            assert!(p.across.iter().any(|&v| v > 0), "must have across clues");
            assert!(p.down.iter().any(|&v| v > 0), "must have down clues");

            let png = render_kakuro_png(&p, false, 24);
            assert!(image::load_from_memory(&png).is_ok());
            let sol = render_kakuro_png(&p, true, 24);
            assert!(image::load_from_memory(&sol).is_ok());
        }
    }

    #[test]
    fn test_kakuro_is_deterministic_and_cached() {
        let a = generate_kakuro(8, 987_654);
        let b = generate_kakuro(8, 987_654);
        assert_eq!(a, b, "same seed must give the same puzzle");
        assert_eq!(
            generate_kakuro_cached(8, 987_654),
            a,
            "cache must return the same puzzle"
        );
        let c = generate_kakuro(8, 987_655);
        assert_ne!(a, c, "a different seed should give a different puzzle");
    }

    #[test]
    fn test_kakuro_size_is_clamped() {
        assert_eq!(generate_kakuro(3, 42).size, 7);
        assert_eq!(generate_kakuro(99, 42).size, 9);
    }

    #[test]
    fn test_kakuro_renders_at_small_cell_sizes() {
        let p = generate_kakuro(9, 55_555);
        let png = render_kakuro_png(&p, false, 13);
        assert!(image::load_from_memory(&png).is_ok());
        let png = render_kakuro_png(&p, true, 12);
        assert!(image::load_from_memory(&png).is_ok());
    }
}
