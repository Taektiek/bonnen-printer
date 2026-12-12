//! Killer Sudoku: a 9×9 Sudoku where the only givens are the sums of small
//! dashed-border cages (2–4 connected cells with all-distinct digits).
//! The puzzle grid shows cage borders + cage sums only; uniqueness is checked
//! with a backtracking solver over row/col/box/cage-sum constraints.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use super::rng::Rng;
use super::sudoku::{generate_sudoku, SudokuDifficulty};
use crate::simulator::font5x7::glyph_columns_msb_top;

const N: usize = 9;
const CELLS: usize = N * N;
const FULL_MASK: u16 = 0b1111_1110; // bits 1..=9

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillerSudokuPuzzle {
    /// Always 9 (fixed 9×9 grid).
    pub size: usize,
    pub seed: u64,
    /// Cage ID per cell, row-major `[r * 9 + c]`.
    pub cage_of: Vec<usize>,
    /// Sum of the solution digits per cage (max 30 for a size-4 cage, fits u16).
    pub cage_sum: Vec<u16>,
    /// Full solution grid (from the shared sudoku generator).
    pub solution: [[u8; 9]; 9],
}

static CACHE: OnceLock<Mutex<HashMap<(usize, u64), KillerSudokuPuzzle>>> = OnceLock::new();

pub fn generate_killer_sudoku_cached(size: usize, seed: u64) -> KillerSudokuPuzzle {
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(p) = g.get(&(size, seed)) {
            return p.clone();
        }
    }
    let p = generate_killer_sudoku(size, seed);
    if let Ok(mut g) = cache.lock() {
        if g.len() > 64 {
            g.clear();
        }
        g.insert((size, seed), p.clone());
    }
    p
}

/// Partition the 81 cells into connected cages of size 2..=4 whose solution
/// digits are all distinct. Returns `None` if a size-1 cage cannot be merged
/// away (the caller then retries the whole partition).
fn generate_cages(solution: &[[u8; 9]; 9], rng: &mut Rng) -> Option<(Vec<usize>, Vec<u16>)> {
    let mut cage_of = vec![usize::MAX; CELLS];
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut order: Vec<usize> = (0..CELLS).collect();
    rng.shuffle(&mut order);

    for &start in &order {
        if cage_of[start] != usize::MAX {
            continue;
        }
        let cid = members.len();
        // Prefer cages of size 2..=4
        let target = 2 + rng.gen_range(3); // 2, 3, or 4
        let mut cage = vec![start];
        cage_of[start] = cid;
        // Only grow into cells whose digit is not yet in the cage, so the
        // all-distinct rule holds by construction (cages that would repeat a
        // digit are rejected as growth candidates).
        let mut used_digits = 1u16 << solution[start / N][start % N];

        while cage.len() < target {
            let mut candidates = Vec::new();
            for &cell in &cage {
                let r = cell / N;
                let c = cell % N;
                for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                    let nr = r as isize + dr;
                    let nc = c as isize + dc;
                    if nr >= 0 && nr < N as isize && nc >= 0 && nc < N as isize {
                        let ni = nr as usize * N + nc as usize;
                        let d = solution[ni / N][ni % N];
                        if cage_of[ni] == usize::MAX
                            && (used_digits & (1u16 << d)) == 0
                            && !candidates.contains(&ni)
                        {
                            candidates.push(ni);
                        }
                    }
                }
            }
            if candidates.is_empty() {
                break;
            }
            let pick = candidates[rng.gen_range(candidates.len())];
            cage_of[pick] = cid;
            used_digits |= 1u16 << solution[pick / N][pick % N];
            cage.push(pick);
        }
        members.push(cage);
    }

    let mut sizes: Vec<usize> = members.iter().map(|m| m.len()).collect();

    // Merge leftover size-1 cages into an adjacent cage when the combined cage
    // stays within size 4 and the digits remain distinct.
    for idx in 0..CELLS {
        let cid = cage_of[idx];
        if sizes[cid] != 1 {
            continue;
        }
        let r = idx / N;
        let c = idx % N;
        let d0 = solution[r][c];
        let mut merged = false;
        for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
            let nr = r as isize + dr;
            let nc = c as isize + dc;
            if nr >= 0 && nr < N as isize && nc >= 0 && nc < N as isize {
                let ncid = cage_of[nr as usize * N + nc as usize];
                if ncid != cid && sizes[ncid] + 1 <= 4 {
                    let distinct = members[ncid]
                        .iter()
                        .all(|&m| solution[m / N][m % N] != d0);
                    if distinct {
                        cage_of[idx] = ncid;
                        members[ncid].push(idx);
                        sizes[ncid] += 1;
                        sizes[cid] = 0;
                        merged = true;
                        break;
                    }
                }
            }
        }
        if !merged {
            return None;
        }
    }

    // Renumber cages compactly and compute the cage sums.
    let mut out_of = vec![0usize; CELLS];
    let mut cage_sum: Vec<u16> = Vec::new();
    for (old, m) in members.iter().enumerate() {
        if sizes[old] == 0 {
            continue; // merged away
        }
        let id = cage_sum.len();
        let mut sum = 0u16;
        for &cell in m {
            if cage_of[cell] != old {
                continue; // moved to another cage during merging
            }
            out_of[cell] = id;
            sum += solution[cell / N][cell % N] as u16;
        }
        cage_sum.push(sum);
    }

    Some((out_of, cage_sum))
}

/// Count solutions of the cage-sum puzzle up to `limit` using MRV backtracking
/// with row/col/3×3-box, cage-distinct and cage-sum constraints.
pub fn count_killer_sudoku_solutions(
    cage_of: &[usize],
    cage_members: &[Vec<usize>],
    cage_sum: &[u16],
    board: &mut [u8],
    limit: usize,
) -> usize {
    let mut row_mask = [0u16; N];
    let mut col_mask = [0u16; N];
    let mut box_mask = [0u16; N];
    let mut cage_mask = vec![0u16; cage_sum.len()];
    let mut cage_filled = vec![0usize; cage_sum.len()];
    let mut cage_total = vec![0u16; cage_sum.len()];

    for idx in 0..CELLS {
        let v = board[idx];
        if v == 0 {
            continue;
        }
        if !(1..=9).contains(&v) {
            return 0;
        }
        let r = idx / N;
        let c = idx % N;
        let b = (r / 3) * 3 + c / 3;
        let cid = cage_of[idx];
        let bit = 1u16 << v;
        if row_mask[r] & bit != 0
            || col_mask[c] & bit != 0
            || box_mask[b] & bit != 0
            || cage_mask[cid] & bit != 0
        {
            return 0;
        }
        row_mask[r] |= bit;
        col_mask[c] |= bit;
        box_mask[b] |= bit;
        cage_mask[cid] |= bit;
        cage_filled[cid] += 1;
        cage_total[cid] += v as u16;
        if cage_total[cid] > cage_sum[cid] {
            return 0;
        }
        if cage_filled[cid] == cage_members[cid].len() && cage_total[cid] != cage_sum[cid] {
            return 0;
        }
    }

    fn rec(
        cage_of: &[usize],
        cage_members: &[Vec<usize>],
        cage_sum: &[u16],
        board: &mut [u8],
        row_mask: &mut [u16; N],
        col_mask: &mut [u16; N],
        box_mask: &mut [u16; N],
        cage_mask: &mut [u16],
        cage_filled: &mut [usize],
        cage_total: &mut [u16],
        limit: usize,
    ) -> usize {
        if limit == 0 {
            return 0;
        }
        // Pick the empty cell with the fewest remaining candidates (MRV).
        let mut best: Option<(usize, u16, u32)> = None;
        for idx in 0..CELLS {
            if board[idx] == 0 {
                let r = idx / N;
                let c = idx % N;
                let b = (r / 3) * 3 + c / 3;
                let cid = cage_of[idx];
                let mut mask = 0u16;
                let mut cnt = 0u32;
                for d in 1..=9u8 {
                    let bit = 1u16 << d;
                    if row_mask[r] & bit == 0
                        && col_mask[c] & bit == 0
                        && box_mask[b] & bit == 0
                        && cage_mask[cid] & bit == 0
                        && cage_total[cid] + d as u16 <= cage_sum[cid]
                    {
                        mask |= bit;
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
            return 1; // no empty cells: all constraints already verified
        };
        let r = idx / N;
        let c = idx % N;
        let b = (r / 3) * 3 + c / 3;
        let cid = cage_of[idx];
        let cage_len = cage_members[cid].len();

        let mut total = 0;
        for d in 1..=9u8 {
            if mask & (1u16 << d) == 0 {
                continue;
            }
            let bit = 1u16 << d;
            board[idx] = d;
            row_mask[r] |= bit;
            col_mask[c] |= bit;
            box_mask[b] |= bit;
            cage_mask[cid] |= bit;
            cage_filled[cid] += 1;
            cage_total[cid] += d as u16;
            // A completed cage must hit its sum exactly (never above it).
            let cage_ok =
                cage_filled[cid] < cage_len || cage_total[cid] == cage_sum[cid];
            if cage_ok {
                total += rec(
                    cage_of,
                    cage_members,
                    cage_sum,
                    board,
                    row_mask,
                    col_mask,
                    box_mask,
                    cage_mask,
                    cage_filled,
                    cage_total,
                    limit - total,
                );
            }
            row_mask[r] &= !bit;
            col_mask[c] &= !bit;
            box_mask[b] &= !bit;
            cage_mask[cid] &= !bit;
            cage_filled[cid] -= 1;
            cage_total[cid] -= d as u16;
            board[idx] = 0;
            if total >= limit {
                return total;
            }
        }
        total
    }

    rec(
        cage_of,
        cage_members,
        cage_sum,
        board,
        &mut row_mask,
        &mut col_mask,
        &mut box_mask,
        &mut cage_mask,
        &mut cage_filled,
        &mut cage_total,
        limit,
    )
}

/// Generate a Killer Sudoku puzzle with a guaranteed unique solution.
/// The solution grid comes from the shared sudoku generator; if a random cage
/// partition does not yield a unique solution the whole generation is retried
/// with the advanced rng.
pub fn generate_killer_sudoku(_size: usize, seed: u64) -> KillerSudokuPuzzle {
    let mut rng = Rng::new(seed);
    for attempt in 0..128u64 {
        let sol_seed = if attempt == 0 {
            seed
        } else {
            seed.wrapping_add(attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        };
        let solution = generate_sudoku(SudokuDifficulty::Medium, sol_seed).solution;
        let Some((cage_of, cage_sum)) = generate_cages(&solution, &mut rng) else {
            continue;
        };
        let mut cage_members = vec![Vec::new(); cage_sum.len()];
        for (idx, &cid) in cage_of.iter().enumerate() {
            cage_members[cid].push(idx);
        }
        let mut board = vec![0u8; CELLS];
        if count_killer_sudoku_solutions(&cage_of, &cage_members, &cage_sum, &mut board, 2) == 1 {
            return KillerSudokuPuzzle {
                size: N,
                seed,
                cage_of,
                cage_sum,
                solution,
            };
        }
    }
    panic!("generate_killer_sudoku: no unique cage layout found for seed {seed}");
}

/// Check a puzzle against all Killer Sudoku rules: valid sudoku solution,
/// connected cages of size 2..=4 with distinct digits and matching sums.
pub fn validate_killer_sudoku(p: &KillerSudokuPuzzle) -> bool {
    if p.size != N || p.cage_of.len() != CELLS {
        return false;
    }
    // Solution: each row, column and 3×3 box contains 1..=9 exactly once.
    for i in 0..N {
        let mut row_mask = 0u16;
        let mut col_mask = 0u16;
        for j in 0..N {
            let rv = p.solution[i][j];
            let cv = p.solution[j][i];
            if !(1..=9).contains(&rv) || !(1..=9).contains(&cv) {
                return false;
            }
            row_mask |= 1u16 << rv;
            col_mask |= 1u16 << cv;
        }
        if row_mask != FULL_MASK || col_mask != FULL_MASK {
            return false;
        }
    }
    for br in 0..3 {
        for bc in 0..3 {
            let mut m = 0u16;
            for dr in 0..3 {
                for dc in 0..3 {
                    m |= 1u16 << p.solution[br * 3 + dr][bc * 3 + dc];
                }
            }
            if m != FULL_MASK {
                return false;
            }
        }
    }
    // Cages: cover the grid, connected, size 2..=4, distinct digits, sum match.
    let ncages = p.cage_sum.len();
    let mut members = vec![Vec::new(); ncages];
    for (idx, &cid) in p.cage_of.iter().enumerate() {
        if cid >= ncages {
            return false;
        }
        members[cid].push(idx);
    }
    for (cid, m) in members.iter().enumerate() {
        if !(2..=4).contains(&m.len()) {
            return false;
        }
        let mut seen = vec![false; CELLS];
        let mut stack = vec![m[0]];
        seen[m[0]] = true;
        let mut count = 0usize;
        while let Some(cell) = stack.pop() {
            count += 1;
            let r = cell / N;
            let c = cell % N;
            for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr >= 0 && nr < N as isize && nc >= 0 && nc < N as isize {
                    let ni = nr as usize * N + nc as usize;
                    if p.cage_of[ni] == cid && !seen[ni] {
                        seen[ni] = true;
                        stack.push(ni);
                    }
                }
            }
        }
        if count != m.len() {
            return false;
        }
        let mut digit_mask = 0u16;
        let mut sum = 0u16;
        for &cell in m {
            let d = p.solution[cell / N][cell % N];
            if digit_mask & (1u16 << d) != 0 {
                return false;
            }
            digit_mask |= 1u16 << d;
            sum += d as u16;
        }
        if sum != p.cage_sum[cid] {
            return false;
        }
    }
    true
}

const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

fn draw_glyph(img: &mut RgbaImage, total: u32, ch: char, ox: u32, oy: u32, scale: u32) {
    let cols = glyph_columns_msb_top(ch);
    for (ci, &col_byte) in cols.iter().enumerate() {
        for row in 0..7u32 {
            if (col_byte & (1 << (7 - row))) != 0 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = ox + ci as u32 * scale + dx;
                        let py = oy + row * scale + dy;
                        if px < total && py < total {
                            img.put_pixel(px, py, BLACK);
                        }
                    }
                }
            }
        }
    }
}

/// Render the 9×9 grid: thick 3px 3×3-box lines, thin 1px inner lines, dashed
/// thin borders between different cages, and the small cage sum in the top-left
/// cell of each cage. With `show_solution` all digits are drawn centered.
pub fn render_killer_sudoku_png(
    p: &KillerSudokuPuzzle,
    show_solution: bool,
    cell_px: u32,
) -> Vec<u8> {
    let thick = 3u32;
    let thin = 1u32;
    let cell_px = cell_px.max(11);
    let total = 9 * cell_px + 4 * thick + 6 * thin;
    let mut img = RgbaImage::from_pixel(total, total, WHITE);

    // Boundary start positions bpos[0..=9] and cell origins pos[0..9].
    let mut bpos = [0u32; 10];
    let mut cur = 0u32;
    for (i, b) in bpos.iter_mut().enumerate() {
        *b = cur;
        let t = if i % 3 == 0 { thick } else { thin };
        cur += t + cell_px;
    }
    debug_assert_eq!(cur, total);
    let mut pos = [0u32; 9];
    for i in 0..9 {
        pos[i] = bpos[i] + if i % 3 == 0 { thick } else { thin };
    }

    let set = |img: &mut RgbaImage, x: u32, y: u32| {
        if x < total && y < total {
            img.put_pixel(x, y, BLACK);
        }
    };

    // Thick 3px lines around the 3×3 boxes (and the outer frame), solid.
    for &i in &[0usize, 3, 6, 9] {
        for t in 0..thick {
            for k in 0..total {
                set(&mut img, bpos[i] + t, k);
                set(&mut img, k, bpos[i] + t);
            }
        }
    }

    // Thin 1px inner lines; dashed where the line separates two different cages.
    for i in 1..9 {
        if i % 3 == 0 {
            continue; // already drawn thick
        }
        // Vertical boundary between column i-1 and column i.
        for r in 0..N {
            let y0 = pos[r];
            let y1 = y0 + cell_px - 1;
            if p.cage_of[r * N + (i - 1)] != p.cage_of[r * N + i] {
                let mut y = y0;
                while y <= y1 {
                    set(&mut img, bpos[i], y);
                    y += 2;
                }
            } else {
                for y in y0..=y1 {
                    set(&mut img, bpos[i], y);
                }
            }
        }
        // Horizontal boundary between row i-1 and row i.
        for c in 0..N {
            let x0 = pos[c];
            let x1 = x0 + cell_px - 1;
            if p.cage_of[(i - 1) * N + c] != p.cage_of[i * N + c] {
                let mut x = x0;
                while x <= x1 {
                    set(&mut img, x, bpos[i]);
                    x += 2;
                }
            } else {
                for x in x0..=x1 {
                    set(&mut img, x, bpos[i]);
                }
            }
        }
    }

    // Small (scale 1) cage sum in the top-left cell of each cage.
    let ncages = p.cage_sum.len();
    let mut top_left = vec![usize::MAX; ncages];
    for idx in 0..CELLS {
        let cid = p.cage_of[idx];
        if top_left[cid] == usize::MAX || idx < top_left[cid] {
            top_left[cid] = idx;
        }
    }
    for (cid, &idx) in top_left.iter().enumerate() {
        if idx == usize::MAX {
            continue;
        }
        let r = idx / N;
        let c = idx % N;
        let text = p.cage_sum[cid].to_string();
        let ox = pos[c] + 1;
        let oy = pos[r] + 1;
        for (k, ch) in text.chars().enumerate() {
            draw_glyph(&mut img, total, ch, ox + k as u32 * 6, oy, 1);
        }
    }

    // Solution digits, centered (scale 2 when the cell is large enough).
    if show_solution {
        let scale = if cell_px >= 22 { 2u32 } else { 1u32 };
        let gw = 5 * scale;
        let gh = 7 * scale;
        for r in 0..N {
            for c in 0..N {
                let v = p.solution[r][c];
                if !(1..=9).contains(&v) {
                    continue;
                }
                let ox = pos[c] + cell_px.saturating_sub(gw) / 2;
                let oy = pos[r] + cell_px.saturating_sub(gh) / 2;
                draw_glyph(&mut img, total, (b'0' + v) as char, ox, oy, scale);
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
    fn test_killer_sudoku_is_valid_unique_and_renders() {
        let p = generate_killer_sudoku(9, 424_242);
        assert_eq!(p.size, 9);
        assert!(validate_killer_sudoku(&p), "generated puzzle must satisfy all rules");

        // Cages: 81 cells covered, 21..=40 cages of size 2..=4
        let ncages = p.cage_sum.len();
        assert!((21..=40).contains(&ncages));
        let mut cage_members = vec![Vec::new(); ncages];
        for (idx, &cid) in p.cage_of.iter().enumerate() {
            cage_members[cid].push(idx);
        }
        assert!(cage_members.iter().all(|m| (2..=4).contains(&m.len())));

        // Unique solution: empty board solves to exactly 1, and the stored
        // solution is that solution.
        let mut board = vec![0u8; CELLS];
        assert_eq!(
            count_killer_sudoku_solutions(&p.cage_of, &cage_members, &p.cage_sum, &mut board, 2),
            1
        );
        let mut sol_board: Vec<u8> = (0..9).flat_map(|r| (0..9).map(move |c| p.solution[r][c])).collect();
        assert_eq!(
            count_killer_sudoku_solutions(&p.cage_of, &cage_members, &p.cage_sum, &mut sol_board, 2),
            1
        );

        // Deterministic + cached
        let again = generate_killer_sudoku(9, 424_242);
        assert_eq!(p, again);
        assert_eq!(p, generate_killer_sudoku_cached(9, 424_242));

        // Renders decode as PNG, both puzzle and solution views
        let png = render_killer_sudoku_png(&p, false, 19);
        assert!(image::load_from_memory(&png).is_ok());
        let png_sol = render_killer_sudoku_png(&p, true, 19);
        assert!(image::load_from_memory(&png_sol).is_ok());
        let png_small = render_killer_sudoku_png(&p, false, 13);
        assert!(image::load_from_memory(&png_small).is_ok());
    }

    #[test]
    fn test_killer_sudoku_multiple_seeds_unique() {
        for seed in [1u64, 777_001, 31337, 999_999] {
            let p = generate_killer_sudoku(9, seed);
            assert!(validate_killer_sudoku(&p), "seed {seed} must validate");
            let mut cage_members = vec![Vec::new(); p.cage_sum.len()];
            for (idx, &cid) in p.cage_of.iter().enumerate() {
                cage_members[cid].push(idx);
            }
            let mut board = vec![0u8; CELLS];
            assert_eq!(
                count_killer_sudoku_solutions(&p.cage_of, &cage_members, &p.cage_sum, &mut board, 2),
                1,
                "seed {seed} must have a unique solution"
            );
            let png = render_killer_sudoku_png(&p, true, 22);
            assert!(image::load_from_memory(&png).is_ok());
        }
    }
}
