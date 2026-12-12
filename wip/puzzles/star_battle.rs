//! Star Battle: place stars so that every row, every column and every region
//! contains exactly `stars_per_line` stars, and no two stars touch (not even
//! diagonally). Following the common convention, an `n x n` grid is divided
//! into `n` connected regions of roughly equal size.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use super::rng::Rng;
use crate::simulator::font5x7::glyph_columns_msb_top;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StarBattlePuzzle {
    pub size: usize,
    /// Region ID for each cell `[r * size + c]`; `size` regions in total.
    pub region_of: Vec<usize>,
    /// Sorted cell indices `[r * size + c]` of the unique star placement.
    pub stars: Vec<usize>,
    /// Stars required per row, per column and per region.
    pub stars_per_line: usize,
    pub seed: u64,
}

static STAR_BATTLE_CACHE: OnceLock<Mutex<HashMap<(usize, u64), StarBattlePuzzle>>> = OnceLock::new();

pub fn generate_star_battle_cached(size: usize, seed: u64) -> StarBattlePuzzle {
    let cache = STAR_BATTLE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(p) = g.get(&(size, seed)) {
            return p.clone();
        }
    }
    let p = generate_star_battle(size, seed);
    if let Ok(mut g) = cache.lock() {
        if g.len() > 64 {
            g.clear();
        }
        g.insert((size, seed), p.clone());
    }
    p
}

/// Find one random star placement with exactly `k` stars per row and column
/// and no two stars touching (row-by-row randomized backtracking, ignoring
/// regions). Returns the star cell indices, or `None` if the budget ran out.
fn random_star_placement(n: usize, k: usize, rng: &mut Rng) -> Option<Vec<usize>> {
    let mut stars = vec![false; n * n];
    let mut col_cnt = vec![0usize; n];
    let mut budget = 1_000_000usize;
    let mut chosen: Vec<usize> = Vec::new();

    fn pick(
        row: usize,
        cand: &[usize],
        start: usize,
        left: usize,
        n: usize,
        k: usize,
        stars: &mut Vec<bool>,
        col_cnt: &mut Vec<usize>,
        chosen: &mut Vec<usize>,
        budget: &mut usize,
        rng: &mut Rng,
    ) -> bool {
        if left == 0 {
            return bt_row(row + 1, n, k, stars, col_cnt, chosen, budget, rng);
        }
        if cand.len() - start < left {
            return false;
        }
        for i in start..cand.len() {
            let c = cand[i];
            if col_cnt[c] >= k {
                continue;
            }
            // no touching, not even diagonally (only earlier rows / same row so far)
            let mut ok = true;
            for cc in (c.saturating_sub(1))..=(c + 1).min(n - 1) {
                if cc != c && stars[row * n + cc] {
                    ok = false;
                    break;
                }
            }
            if ok && row > 0 {
                for cc in (c.saturating_sub(1))..=(c + 1).min(n - 1) {
                    if stars[(row - 1) * n + cc] {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                continue;
            }
            if *budget == 0 {
                return false;
            }
            *budget -= 1;
            let idx = row * n + c;
            stars[idx] = true;
            col_cnt[c] += 1;
            chosen.push(idx);
            if pick(row, cand, i + 1, left - 1, n, k, stars, col_cnt, chosen, budget, rng) {
                return true;
            }
            chosen.pop();
            col_cnt[c] -= 1;
            stars[idx] = false;
        }
        false
    }

    fn bt_row(
        row: usize,
        n: usize,
        k: usize,
        stars: &mut Vec<bool>,
        col_cnt: &mut Vec<usize>,
        chosen: &mut Vec<usize>,
        budget: &mut usize,
        rng: &mut Rng,
    ) -> bool {
        if row == n {
            return true;
        }
        let mut cand: Vec<usize> = (0..n).filter(|&c| col_cnt[c] < k).collect();
        if cand.len() < k {
            return false;
        }
        rng.shuffle(&mut cand);
        pick(row, &cand, 0, k, n, k, stars, col_cnt, chosen, budget, rng)
    }

    if bt_row(0, n, k, &mut stars, &mut col_cnt, &mut chosen, &mut budget, rng) {
        chosen.sort_unstable();
        Some(chosen)
    } else {
        None
    }
}

/// Partition the grid into `n` connected regions such that each region
/// contains exactly `k` of the given stars: pair up the stars randomly, seed
/// one region per pair, then grow the regions over the remaining (star-free)
/// cells by balanced randomized expansion. Returns `None` if some region ends
/// up disconnected (the caller then retries with a fresh pairing).
fn regions_from_stars(n: usize, stars: &[usize], k: usize, rng: &mut Rng) -> Option<Vec<usize>> {
    let total = n * n;
    let region_count = n;
    let mut region_of = vec![usize::MAX; total];

    // Seed each region with one random group of k stars.
    let mut star_order = stars.to_vec();
    rng.shuffle(&mut star_order);
    for (rid, group) in star_order.chunks(k).enumerate() {
        for &s in group {
            region_of[s] = rid;
        }
    }

    // Grow: repeatedly assign a cell adjacent to the currently smallest region.
    let mut sizes: Vec<usize> = vec![k; region_count];
    loop {
        let mut candidates: Vec<(usize, usize)> = Vec::new(); // (cell, region)
        for idx in 0..total {
            if region_of[idx] != usize::MAX {
                continue;
            }
            let r = idx / n;
            let c = idx % n;
            for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                    let ni = nr as usize * n + nc as usize;
                    let rid = region_of[ni];
                    if rid != usize::MAX && !candidates.contains(&(idx, rid)) {
                        candidates.push((idx, rid));
                    }
                }
            }
        }
        if candidates.is_empty() {
            break; // every cell assigned
        }
        let min_size = candidates.iter().map(|&(_, rid)| sizes[rid]).min().unwrap();
        let pool: Vec<(usize, usize)> = candidates
            .into_iter()
            .filter(|&(_, rid)| sizes[rid] == min_size)
            .collect();
        let (cell, rid) = pool[rng.gen_range(pool.len())];
        region_of[cell] = rid;
        sizes[rid] += 1;
    }

    // Every region must be connected.
    for g in 0..region_count {
        let start = match region_of.iter().position(|&r| r == g) {
            Some(i) => i,
            None => return None,
        };
        let mut seen = vec![false; total];
        let mut stack = vec![start];
        seen[start] = true;
        let mut reached = 0usize;
        while let Some(idx) = stack.pop() {
            reached += 1;
            let r = idx / n;
            let c = idx % n;
            for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                    let ni = nr as usize * n + nc as usize;
                    if region_of[ni] == g && !seen[ni] {
                        seen[ni] = true;
                        stack.push(ni);
                    }
                }
            }
        }
        if reached != sizes[g] {
            return None;
        }
    }
    Some(region_of)
}

/// Count star placements satisfying all rules, up to `limit`. Returns `limit`
/// if the search budget is exhausted before the search completes (conservative:
/// such puzzles are treated as non-unique by the generator).
///
/// Row-by-row backtracking over 128-bit cell masks: `blocked` marks stars and
/// their 8-neighbourhood, `col_avail` / `reg_avail` mark columns / regions that
/// still accept stars.
pub fn count_star_battle_solutions(
    size: usize,
    region_of: &[usize],
    stars_per_line: usize,
    limit: usize,
) -> usize {
    let n = size;
    let k = stars_per_line;
    let cells = n * n;
    let region_count = region_of.iter().copied().max().unwrap_or(0) + 1;

    // Per-cell block mask (the cell plus its 8 neighbours).
    let mut block_mask = vec![0u128; cells];
    for r in 0..n {
        for c in 0..n {
            let idx = r * n + c;
            let mut m = 0u128;
            for dr in -1isize..=1 {
                for dc in -1isize..=1 {
                    let nr = r as isize + dr;
                    let nc = c as isize + dc;
                    if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                        m |= 1u128 << (nr as usize * n + nc as usize);
                    }
                }
            }
            block_mask[idx] = m;
        }
    }
    // Column masks and region masks.
    let mut col_mask = vec![0u128; n];
    let mut reg_mask = vec![0u128; region_count];
    let mut row_mask = vec![0u128; n];
    for r in 0..n {
        for c in 0..n {
            let idx = r * n + c;
            col_mask[c] |= 1u128 << idx;
            row_mask[r] |= 1u128 << idx;
            reg_mask[region_of[idx]] |= 1u128 << idx;
        }
    }
    // Cells of each region in rows `r..n`, for a region-capacity prune.
    let mut reg_cells_below = vec![vec![0usize; n + 1]; region_count];
    for g in 0..region_count {
        for r in (0..n).rev() {
            let in_row = (0..n).filter(|&c| region_of[r * n + c] == g).count();
            reg_cells_below[g][r] = reg_cells_below[g][r + 1] + in_row;
        }
    }

    let mut col_cnt = vec![0usize; n];
    let mut reg_cnt = vec![0usize; region_count];
    let mut count = 0usize;
    let mut budget = 400_000usize;

    // Choose `k` cells of `cand` for `row`; `placed` holds the row's picks so far.
    fn pick(
        row: usize,
        cand: u128,
        left: usize,
        placed: u128,
        n: usize,
        k: usize,
        region_of: &[usize],
        block_mask: &[u128],
        col_mask: &[u128],
        reg_mask: &[u128],
        reg_cells_below: &[Vec<usize>],
        col_cnt: &mut Vec<usize>,
        reg_cnt: &mut Vec<usize>,
        blocked: &mut u128,
        col_avail: &mut u128,
        reg_avail: &mut u128,
        count: &mut usize,
        limit: usize,
        budget: &mut usize,
    ) {
        if *count >= limit || *budget == 0 {
            return;
        }
        if left == 0 {
            bt_row(row + 1, n, k, region_of, block_mask, col_mask, reg_mask, reg_cells_below, col_cnt, reg_cnt, blocked, col_avail, reg_avail, count, limit, budget);
            return;
        }
        let mut rest = cand & !placed;
        while rest != 0 && *count < limit && *budget > 0 {
            let bit = rest & rest.wrapping_neg();
            rest &= !bit;
            let idx = bit.trailing_zeros() as usize;
            // must not touch the other picks of this row
            if placed & block_mask[idx] != 0 {
                continue;
            }
            *budget -= 1;
            let c = idx % n;
            let g = region_of[idx];
            col_cnt[c] += 1;
            reg_cnt[g] += 1;
            let old_col = *col_avail;
            let old_reg = *reg_avail;
            if col_cnt[c] == k {
                *col_avail &= !col_mask[c];
            }
            if reg_cnt[g] == k {
                *reg_avail &= !reg_mask[g];
            }
            let old_blocked = *blocked;
            *blocked |= block_mask[idx];
            pick(row, cand, left - 1, placed | bit, n, k, region_of, block_mask, col_mask, reg_mask, reg_cells_below, col_cnt, reg_cnt, blocked, col_avail, reg_avail, count, limit, budget);
            *blocked = old_blocked;
            *col_avail = old_col;
            *reg_avail = old_reg;
            reg_cnt[g] -= 1;
            col_cnt[c] -= 1;
        }
    }

    fn bt_row(
        row: usize,
        n: usize,
        k: usize,
        region_of: &[usize],
        block_mask: &[u128],
        col_mask: &[u128],
        reg_mask: &[u128],
        reg_cells_below: &[Vec<usize>],
        col_cnt: &mut Vec<usize>,
        reg_cnt: &mut Vec<usize>,
        blocked: &mut u128,
        col_avail: &mut u128,
        reg_avail: &mut u128,
        count: &mut usize,
        limit: usize,
        budget: &mut usize,
    ) {
        if *count >= limit || *budget == 0 {
            return;
        }
        if row == n {
            *count += 1;
            return;
        }
        // Prune: every column / region must still be able to reach k stars.
        let remaining_rows = n - row;
        if (0..n).any(|c| col_cnt[c] + remaining_rows < k) {
            return;
        }
        if (0..reg_cnt.len()).any(|g| reg_cnt[g] + reg_cells_below[g][row] < k) {
            return;
        }
        let cand = row_mask_bit(n, row) & !*blocked & *col_avail & *reg_avail;
        if cand.count_ones() < k as u32 {
            return;
        }
        pick(row, cand, k, 0, n, k, region_of, block_mask, col_mask, reg_mask, reg_cells_below, col_cnt, reg_cnt, blocked, col_avail, reg_avail, count, limit, budget);
    }

    fn row_mask_bit(n: usize, row: usize) -> u128 {
        let lo = row * n;
        ((1u128 << n) - 1) << lo
    }

    let mut blocked = 0u128;
    let mut col_avail = !0u128; // masked per row anyway
    let mut reg_avail = !0u128;
    // restrict avail masks to the grid cells
    let grid_mask = if cells >= 128 { !0u128 } else { (1u128 << cells) - 1 };
    col_avail &= grid_mask;
    reg_avail &= grid_mask;
    bt_row(0, n, k, region_of, &block_mask, &col_mask, &reg_mask, &reg_cells_below, &mut col_cnt, &mut reg_cnt, &mut blocked, &mut col_avail, &mut reg_avail, &mut count, limit, &mut budget);
    if budget == 0 && count < limit {
        return limit; // search incomplete: report as non-unique
    }
    count
}

/// Validate a star placement against all Star Battle rules.
pub fn validate_star_battle(p: &StarBattlePuzzle) -> bool {
    let n = p.size;
    let k = p.stars_per_line;
    if p.region_of.len() != n * n || p.stars.len() != n * k {
        return false;
    }
    // sorted and unique
    if p.stars.windows(2).any(|w| w[0] >= w[1]) {
        return false;
    }
    let mut in_star = vec![false; n * n];
    for &s in &p.stars {
        if s >= n * n {
            return false;
        }
        in_star[s] = true;
    }
    let region_count = p.region_of.iter().copied().max().unwrap_or(0) + 1;
    let mut row_cnt = vec![0usize; n];
    let mut col_cnt = vec![0usize; n];
    let mut reg_cnt = vec![0usize; region_count];
    for &s in &p.stars {
        row_cnt[s / n] += 1;
        col_cnt[s % n] += 1;
        reg_cnt[p.region_of[s]] += 1;
    }
    if row_cnt.iter().any(|&c| c != k) || col_cnt.iter().any(|&c| c != k) || reg_cnt.iter().any(|&c| c != k)
    {
        return false;
    }
    // no two stars may touch, not even diagonally
    for &s in &p.stars {
        let r = s / n;
        let c = s % n;
        for dr in -1isize..=1 {
            for dc in -1isize..=1 {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n
                    && in_star[nr as usize * n + nc as usize]
                {
                    return false;
                }
            }
        }
    }
    true
}

/// Generate a Star Battle puzzle with a guaranteed unique solution: pick a
/// random valid star placement, build regions around the stars so every region
/// holds exactly `stars_per_line` of them, then verify uniqueness and retry
/// with a fresh placement if there is more than one solution.
pub fn generate_star_battle(size: usize, seed: u64) -> StarBattlePuzzle {
    let n = size.clamp(8, 10);
    let k = 2;
    let mut rng = Rng::new(seed);

    loop {
        let Some(stars) = random_star_placement(n, k, &mut rng) else {
            continue;
        };
        let Some(region_of) = regions_from_stars(n, &stars, k, &mut rng) else {
            continue;
        };
        if count_star_battle_solutions(n, &region_of, k, 2) == 1 {
            return StarBattlePuzzle {
                size: n,
                region_of,
                stars,
                stars_per_line: k,
                seed,
            };
        }
    }
}

/// Render the grid directly with the `image` crate: white background, thick
/// 3px borders where regions differ, thin 1px lines inside a region, and (in
/// the solution view) a '*' glyph scaled to fit in each star cell.
pub fn render_star_battle_png(p: &StarBattlePuzzle, show_solution: bool, cell_px: u32) -> Vec<u8> {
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

    // Outer thick frame
    let o0 = pad;
    let o1 = pad + n * cell_px;
    draw_rect(&mut img, o0, o0, o1, o0 + 2);
    draw_rect(&mut img, o0, o1 - 2, o1, o1);
    draw_rect(&mut img, o0, o0, o0 + 2, o1);
    draw_rect(&mut img, o1 - 2, o0, o1, o1);

    // Internal edges: 3px thick where the region changes, 1px thin otherwise
    for r in 0..p.size {
        for c in 0..p.size {
            let rid = p.region_of[r * p.size + c];
            let x0 = pad + c as u32 * cell_px;
            let y0 = pad + r as u32 * cell_px;
            if c + 1 < p.size {
                let ex = x0 + cell_px;
                if p.region_of[r * p.size + (c + 1)] != rid {
                    draw_rect(&mut img, ex - 1, y0, ex + 1, y0 + cell_px);
                } else {
                    draw_rect(&mut img, ex, y0, ex, y0 + cell_px);
                }
            }
            if r + 1 < p.size {
                let ey = y0 + cell_px;
                if p.region_of[(r + 1) * p.size + c] != rid {
                    draw_rect(&mut img, x0, ey - 1, x0 + cell_px, ey + 1);
                } else {
                    draw_rect(&mut img, x0, ey, x0 + cell_px, ey);
                }
            }
        }
    }

    // Stars in the solution view
    if show_solution {
        let scale = if cell_px >= 22 { 2u32 } else { 1u32 };
        let gw = 5 * scale;
        let gh = 7 * scale;
        let cols = glyph_columns_msb_top('*');
        for &idx in &p.stars {
            let r = idx / p.size;
            let c = idx % p.size;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_star_battle_8x8_is_valid_unique_and_renders() {
        let p = generate_star_battle(8, 424_242);
        assert!(validate_star_battle(&p), "generated star battle must satisfy all rules");
        assert_eq!(
            count_star_battle_solutions(p.size, &p.region_of, p.stars_per_line, 2),
            1,
            "generated star battle must have a unique solution"
        );
        let png = render_star_battle_png(&p, false, 24);
        assert!(image::load_from_memory(&png).is_ok());
        let png_sol = render_star_battle_png(&p, true, 24);
        assert!(image::load_from_memory(&png_sol).is_ok());
    }

    #[test]
    fn test_star_battle_10x10_is_valid_unique_and_cached() {
        let p = generate_star_battle(10, 777_001);
        assert!(validate_star_battle(&p));
        assert_eq!(count_star_battle_solutions(10, &p.region_of, 2, 2), 1);
        let cached = generate_star_battle_cached(10, 777_001);
        assert_eq!(cached, p, "cached generation must return the same puzzle");
        let png = render_star_battle_png(&p, true, 18);
        assert!(image::load_from_memory(&png).is_ok());
    }

    #[test]
    fn test_star_battle_is_deterministic_in_seed() {
        let a = generate_star_battle(8, 123_456);
        let b = generate_star_battle(8, 123_456);
        assert_eq!(a, b);
        let c = generate_star_battle(8, 123_457);
        assert_ne!(a.stars, c.stars, "different seeds should give different puzzles");
    }
}
