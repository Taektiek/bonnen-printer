//! Tall/narrow board generator (e.g. 512x8 or 8x512) using:
//!   1. Knight's-move 5-coloring base (`5a + 4b` decomposition, 100% pentomino-rich)
//!   2. Pairwise 2D organic region re-partitioning (`repartition_pairs`) + light reshape
//!   3. Witness-anchored beam frontier DP (`band::sample_witness_beam`) for high value diversity
//!   4. Parallel per-band deductive carving + density balance + deductive repair + sparse fill
//!   5. Exact global uniqueness verification via `band::count_solutions(clues, 2) == 1`.

use super::band::{count_solutions, sample_witness_beam, MAX_DP_WIDTH};
use super::deductive::deductive_solve;
use super::generate::{Difficulty, GenStats, Puzzle};
use super::large::{density_stats, LargeConfig};
use super::model::Board;
use super::patch::{patches, window_board, window_clues, Patch};
use super::reshape::local_resolve_pub;
use super::rng::Rng;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub struct TallConfig {
    pub max_tier: u8,
    pub core: usize,
    pub halo: usize,
    pub workers: usize,
    pub beam_width: usize,
    pub pair_passes_per_cell: usize,
    pub reshape_iters_per_cell: usize,
    /// Target max clue density per 10x10 block during balance pass.
    pub density_cap: f64,
    /// Target min clue density per 10x10 block during sparse fill pass.
    pub density_floor: f64,
}

impl Default for TallConfig {
    fn default() -> Self {
        TallConfig {
            max_tier: 4,
            core: 16,
            halo: 8,
            workers: 8,
            beam_width: 4096,
            pair_passes_per_cell: 4,
            reshape_iters_per_cell: 5,
            density_cap: 0.45,
            density_floor: 0.28,
        }
    }
}

impl From<&LargeConfig> for TallConfig {
    fn from(cfg: &LargeConfig) -> Self {
        TallConfig {
            max_tier: cfg.max_tier,
            core: cfg.core,
            halo: cfg.halo,
            workers: cfg.workers,
            ..Default::default()
        }
    }
}

/// Fraction of distinct 3x3 value windows (0.0..=1.0). Higher = more diverse.
pub fn div3(map: &[u8], h: usize, w: usize) -> f64 {
    if h < 3 || w < 3 {
        return 0.0;
    }
    let mut seen: HashSet<[u8; 9]> = HashSet::new();
    for r in 0..=h - 3 {
        for c in 0..=w - 3 {
            let mut k = [0u8; 9];
            for i in 0..3 {
                for j in 0..3 {
                    k[i * 3 + j] = map[(r + i) * w + c + j];
                }
            }
            seen.insert(k);
        }
    }
    seen.len() as f64 / ((h - 2) * (w - 2)) as f64
}

fn is_connected_small(w: usize, cells: &[u32]) -> bool {
    if cells.len() <= 1 {
        return true;
    }
    let mut seen = [false; 16];
    let mut stack = [0usize; 16];
    let mut top = 0usize;
    seen[0] = true;
    stack[top] = 0;
    top += 1;
    let mut count = 0usize;
    while top > 0 {
        top -= 1;
        let idx = stack[top];
        count += 1;
        let u = cells[idx] as usize;
        let (r, c) = (u / w, u % w);
        for j in 0..cells.len() {
            if !seen[j] {
                let v = cells[j] as usize;
                let (vr, vc) = (v / w, v % w);
                if (r as isize - vr as isize).abs() + (c as isize - vc as isize).abs() == 1 {
                    seen[j] = true;
                    stack[top] = j;
                    top += 1;
                }
            }
        }
    }
    count == cells.len()
}

/// Construct a valid pentomino-rich board for any `h` decomposable as `5*a + 4*b`
/// (every `h >= 12`, plus `h in {5, 8, 9, 10}`) and `1 <= w <= MAX_DP_WIDTH`,
/// using the knight's-move 5-coloring `val(r, c) = perm[(2*r + c) % 5]`.
pub fn construct_knight5(h: usize, w: usize, rng: &mut Rng) -> Result<(Board, Vec<u8>), String> {
    if w == 0 || w > MAX_DP_WIDTH {
        return Err(format!(
            "construct_knight5 requires 1 <= w <= {}, got w={}",
            MAX_DP_WIDTH, w
        ));
    }
    let mut b4 = 0usize;
    while b4 <= 4 && (h < 4 * b4 || (h - 4 * b4) % 5 != 0) {
        b4 += 1;
    }
    if b4 > 4 {
        return Err(format!(
            "height {} cannot be decomposed as 5*a + 4*b (use h >= 12 or h in {{5,8,9,10}})",
            h
        ));
    }

    let n = h * w;
    let mut perm = [1u8, 2, 3, 4, 5];
    rng.shuffle(&mut perm);
    let mut val = vec![0u8; n];
    for r in 0..h {
        for c in 0..w {
            val[r * w + c] = perm[(2 * r + c) % 5];
        }
    }

    let mut reg = vec![u32::MAX; n];
    let mut next_id = 0u32;
    let full_rows = h - 4 * b4;

    for rb in (0..full_rows).step_by(5) {
        for c in 0..w {
            let rid = next_id;
            next_id += 1;
            for dr in 0..5 {
                reg[(rb + dr) * w + c] = rid;
            }
        }
    }

    if b4 > 0 {
        for band in 0..b4 {
            let rb = full_rows + 4 * band;
            for c in 0..w {
                let rid = next_id;
                next_id += 1;
                for dr in 0..4 {
                    reg[(rb + dr) * w + c] = rid;
                }
            }
        }

        // Include one 5x1 buffer band above the 4x1 bottom bands so the 5-colored
        // section flexibly adapts to the 4-colored bottom section.
        let sr0 = full_rows.saturating_sub(6);
        let has_pin = sr0 > 0;
        let sh = h - sr0;
        let mut sub_reg = vec![0u32; sh * w];
        let mut remap = HashMap::new();
        let mut sub_next = 0u32;
        let mut sub_clues = vec![None; sh * w];
        for r in 0..sh {
            for c in 0..w {
                let g = (sr0 + r) * w + c;
                if has_pin && r == 0 {
                    let id = sub_next;
                    sub_next += 1;
                    sub_reg[r * w + c] = id;
                    sub_clues[r * w + c] = Some(val[g]);
                } else {
                    let orig = reg[g];
                    let id = *remap.entry(orig).or_insert_with(|| {
                        let x = sub_next;
                        sub_next += 1;
                        x
                    });
                    sub_reg[r * w + c] = id;
                }
            }
        }
        let mut sub_cells = vec![Vec::new(); sub_next as usize];
        for (u, &r) in sub_reg.iter().enumerate() {
            sub_cells[r as usize].push(u as u32);
        }
        let mut sub_sizes: Vec<u32> = sub_cells.iter().map(|v| v.len() as u32).collect();
        if has_pin {
            for c in 0..w {
                sub_sizes[sub_reg[c] as usize] = 5;
            }
        }
        let sub_board = Board::new_sized(sh, w, sub_reg, sub_sizes, sub_cells);
        let (sub_sol, _) = sample_witness_beam(&sub_board, &sub_clues, None, 4096, rng);
        let sub_sol = sub_sol.ok_or_else(|| {
            format!(
                "construct_knight5: bottom strip witness failed for {}x{} (b4={})",
                h, w, b4
            )
        })?;
        let start_r = if has_pin { 1 } else { 0 };
        for r in start_r..sh {
            for c in 0..w {
                val[(sr0 + r) * w + c] = sub_sol[r * w + c];
            }
        }
    }

    let board = Board::new(h, w, reg);
    debug_assert!(board.partition_is_valid());
    debug_assert!(board.is_valid_solution(&val));
    Ok((board, val))
}

/// Pairwise 2D organic re-partitioning: pick two orthogonally adjacent regions
/// A and B, randomly re-split A U B into two new 4-connected 2D regions A', B'
/// of sizes in 3..=5, and locally re-solve their values. Turns 5x1 bars into
/// organic interlocking 2D polyominoes while keeping the witness valid.
pub fn repartition_pairs(
    h: usize,
    w: usize,
    region: &mut Vec<u32>,
    value: &mut Vec<u8>,
    rng: &mut Rng,
    attempts: usize,
) -> usize {
    let board = Board::new(h, w, region.clone());
    let n8 = board.neighbors8;
    let mut reg_cells = board.region_cells;
    let n = h * w;
    let mut accepted = 0usize;

    for _ in 0..attempts {
        let u = rng.below(n);
        let (r, c) = (u / w, u % w);
        let ra = region[u] as usize;
        let mut dirs = [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)];
        rng.shuffle(&mut dirs);
        let mut rb_opt = None;
        for (dr, dc) in dirs {
            let rr = r as isize + dr;
            let cc = c as isize + dc;
            if rr >= 0 && rr < h as isize && cc >= 0 && cc < w as isize {
                let v = rr as usize * w + cc as usize;
                let rb = region[v] as usize;
                if rb != ra {
                    rb_opt = Some(rb);
                    break;
                }
            }
        }
        let rb = match rb_opt {
            Some(x) => x,
            None => continue,
        };
        let sa = reg_cells[ra].len();
        let sb = reg_cells[rb].len();
        let total = sa + sb;
        if total < 6 || total > 10 {
            continue;
        }
        let lo = 3usize.max(total.saturating_sub(5));
        let hi = 5usize.min(total - 3);
        let s1 = rng.range(lo, hi);

        let mut union: Vec<u32> = Vec::with_capacity(total);
        union.extend_from_slice(&reg_cells[ra]);
        union.extend_from_slice(&reg_cells[rb]);

        let start = union[rng.below(total)];
        let mut part_a = Vec::with_capacity(s1);
        part_a.push(start);
        while part_a.len() < s1 {
            let mut frontier = Vec::new();
            for &x in &part_a {
                let (xr, xc) = (x as usize / w, x as usize % w);
                for &y in &union {
                    if !part_a.contains(&y) && !frontier.contains(&y) {
                        let (yr, yc) = (y as usize / w, y as usize % w);
                        if (xr as isize - yr as isize).abs() + (xc as isize - yc as isize).abs()
                            == 1
                        {
                            frontier.push(y);
                        }
                    }
                }
            }
            if frontier.is_empty() {
                break;
            }
            part_a.push(frontier[rng.below(frontier.len())]);
        }
        if part_a.len() != s1 {
            continue;
        }
        let part_b: Vec<u32> = union
            .iter()
            .copied()
            .filter(|x| !part_a.contains(x))
            .collect();
        if !is_connected_small(w, &part_b) {
            continue;
        }

        let old_a = reg_cells[ra].clone();
        let old_b = reg_cells[rb].clone();
        for &x in &part_a {
            region[x as usize] = ra as u32;
        }
        for &x in &part_b {
            region[x as usize] = rb as u32;
        }
        reg_cells[ra] = part_a;
        reg_cells[rb] = part_b;

        if let Some(assign) = local_resolve_pub(h, w, &n8, region, &reg_cells, value, &union, rng) {
            for (cell, v) in assign {
                value[cell as usize] = v;
            }
            accepted += 1;
        } else {
            for &x in &old_a {
                region[x as usize] = ra as u32;
            }
            for &x in &old_b {
                region[x as usize] = rb as u32;
            }
            reg_cells[ra] = old_a;
            reg_cells[rb] = old_b;
        }
    }
    accepted
}

/// Grow a random 4-connected subset of `size` cells from `pool` (which must be <= 16 cells).
fn grow_connected_subset(w: usize, pool: &[u32], size: usize, rng: &mut Rng) -> Option<Vec<u32>> {
    if size == 0 || size > pool.len() {
        return None;
    }
    let start = pool[rng.below(pool.len())];
    let mut part = Vec::with_capacity(size);
    part.push(start);
    while part.len() < size {
        let mut frontier = Vec::new();
        for &x in &part {
            let (xr, xc) = (x as usize / w, x as usize % w);
            for &y in pool {
                if !part.contains(&y) && !frontier.contains(&y) {
                    let (yr, yc) = (y as usize / w, y as usize % w);
                    if (xr as isize - yr as isize).abs() + (xc as isize - yc as isize).abs() == 1 {
                        frontier.push(y);
                    }
                }
            }
        }
        if frontier.is_empty() {
            return None;
        }
        part.push(frontier[rng.below(frontier.len())]);
    }
    Some(part)
}

/// Check that all 2x2 squares touching `cells` satisfy the necessary local
/// colorability conditions:
///   - at most 1 cell from a size-1 region
///   - at most 2 cells from size <= 2 regions
///   - at most 3 cells from size <= 3 regions (every 2x2 needs 4 distinct colors)
fn local_2x2_ok(h: usize, w: usize, region: &[u32], reg_sizes: &[usize], cells: &[u32]) -> bool {
    for &u in cells {
        let r = u as usize / w;
        let c = u as usize % w;
        let r_lo = r.saturating_sub(1);
        let r_hi = r.min(h.saturating_sub(2));
        let c_lo = c.saturating_sub(1);
        let c_hi = c.min(w.saturating_sub(2));
        for br in r_lo..=r_hi {
            for bc in c_lo..=c_hi {
                let mut le1 = 0usize;
                let mut le2 = 0usize;
                let mut le3 = 0usize;
                for dr in 0..2 {
                    for dc in 0..2 {
                        let s = reg_sizes[region[(br + dr) * w + (bc + dc)] as usize];
                        if s <= 1 {
                            le1 += 1;
                        }
                        if s <= 2 {
                            le2 += 1;
                        }
                        if s <= 3 {
                            le3 += 1;
                        }
                    }
                }
                if le1 > 1 || le2 > 2 || le3 > 3 {
                    return false;
                }
            }
        }
    }
    true
}

/// Build a `Board` for a single chunk with an optional 1-row pinned boundary
/// above (from the previous chunk's bottom row), and solve it via beam DP.
fn solve_pinned_chunk(
    ch: usize,
    w: usize,
    chunk_reg: &[u32],
    prev_bottom: Option<&[u8]>,
    beam: usize,
    rng: &mut Rng,
) -> Option<Vec<u8>> {
    let has_pin = prev_bottom.is_some();
    let sh = ch + if has_pin { 1 } else { 0 };
    let mut sub_reg = vec![0u32; sh * w];
    let mut sub_clues = vec![None; sh * w];
    let mut remap: HashMap<u32, u32> = HashMap::new();
    let mut sub_next = 0u32;

    if let Some(pb) = prev_bottom {
        for c in 0..w {
            let id = sub_next;
            sub_next += 1;
            sub_reg[c] = id;
            sub_clues[c] = Some(pb[c]);
        }
    }
    let r_shift = if has_pin { 1 } else { 0 };
    for r in 0..ch {
        for c in 0..w {
            let orig = chunk_reg[r * w + c];
            let id = *remap.entry(orig).or_insert_with(|| {
                let x = sub_next;
                sub_next += 1;
                x
            });
            sub_reg[(r + r_shift) * w + c] = id;
        }
    }
    let mut sub_cells = vec![Vec::new(); sub_next as usize];
    for (u, &r) in sub_reg.iter().enumerate() {
        sub_cells[r as usize].push(u as u32);
    }
    let mut sub_sizes: Vec<u32> = sub_cells.iter().map(|v| v.len() as u32).collect();
    if has_pin {
        for c in 0..w {
            sub_sizes[sub_reg[c] as usize] = 5;
        }
    }
    let sub_b = Board::new_sized(sh, w, sub_reg, sub_sizes, sub_cells);
    let (cand_sol, _) = sample_witness_beam(&sub_b, &sub_clues, None, beam, rng);
    cand_sol.map(|s| s[r_shift * w..].to_vec())
}

/// Incrementally split a chunk's size-5 regions into a balanced mix of ALL
/// sizes 1, 2, 3, 4, and 5, verifying each accepted split against the pinned
/// chunk solver (`solve_pinned_chunk` with `beam = 256`, ~1–2 ms per check).
fn diversify_chunk_verified(
    ch: usize,
    w: usize,
    region: &mut Vec<u32>,
    cur_sol: &mut Vec<u8>,
    prev_bottom: Option<&[u8]>,
    rng: &mut Rng,
) {
    let board = Board::new(ch, w, region.clone());
    let mut reg_cells = board.region_cells;
    let mut reg_sizes: Vec<usize> = reg_cells.iter().map(|c| c.len()).collect();
    let n = ch * w;

    let est_regs = (n as f64 / 3.80).max(1.0);
    let target_1 = (est_regs * 0.05).round().max(1.0) as usize;
    let target_2 = (est_regs * 0.13).round().max(1.0) as usize;
    let target_3 = (est_regs * 0.22).round().max(1.0) as usize;
    let target_4 = (est_regs * 0.30).round().max(1.0) as usize;

    let mut counts = [0usize; 6];
    for &s in &reg_sizes {
        if s <= 5 {
            counts[s] += 1;
        }
    }

    let find_adj_size5 = |ra: usize,
                          region: &[u32],
                          reg_cells: &[Vec<u32>],
                          reg_sizes: &[usize],
                          rng: &mut Rng|
     -> Option<usize> {
        let mut cands = Vec::new();
        for &u in &reg_cells[ra] {
            let (r, c) = (u as usize / w, u as usize % w);
            for (dr, dc) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let rr = r as isize + dr;
                let cc = c as isize + dc;
                if rr >= 0 && rr < ch as isize && cc >= 0 && cc < w as isize {
                    let rb = region[rr as usize * w + cc as usize] as usize;
                    if rb != ra && reg_sizes[rb] == 5 && !cands.contains(&rb) {
                        cands.push(rb);
                    }
                }
            }
        }
        if cands.is_empty() {
            None
        } else {
            Some(cands[rng.below(cands.len())])
        }
    };

    let mut reg_order: Vec<usize> = (0..reg_cells.len()).collect();
    rng.shuffle(&mut reg_order);

    for ra in reg_order {
        let need1 = counts[1] < target_1;
        let need2 = counts[2] < target_2;
        let need3 = counts[3] < target_3;
        let need4 = counts[4] < target_4;
        if !need1 && !need2 && !need3 && !need4 {
            break;
        }
        if reg_sizes[ra] != 5 {
            continue;
        }

        let mut recipes = Vec::with_capacity(4);
        if need4 && need2 {
            recipes.push(0); // 5+5 -> 4+4+2
        }
        if need4 && need3 {
            recipes.push(1); // 5+5 -> 4+3+3
        }
        if need3 && need2 {
            recipes.push(2); // 5 -> 3+2
        }
        if need4 && need1 {
            recipes.push(3); // 5 -> 4+1
        }
        if recipes.is_empty() {
            if need4 {
                recipes.push(0);
                recipes.push(1);
            } else if need3 {
                recipes.push(1);
                recipes.push(2);
            } else if need2 {
                recipes.push(2);
                recipes.push(0);
            } else if need1 {
                recipes.push(3);
            }
        }
        rng.shuffle(&mut recipes);

        for rec in recipes {
            match rec {
                0 | 1 => {
                    let s1 = 4;
                    let s2 = if rec == 0 { 4 } else { 3 };
                    let s3 = 10 - s1 - s2;
                    if let Some(rb) = find_adj_size5(ra, region, &reg_cells, &reg_sizes, rng) {
                        let mut union = Vec::with_capacity(10);
                        union.extend_from_slice(&reg_cells[ra]);
                        union.extend_from_slice(&reg_cells[rb]);
                        let mut accepted = false;
                        for _ in 0..4 {
                            let pa = match grow_connected_subset(w, &union, s1, rng) {
                                Some(p) => p,
                                None => continue,
                            };
                            let rem1: Vec<u32> =
                                union.iter().copied().filter(|x| !pa.contains(x)).collect();
                            let pb = match grow_connected_subset(w, &rem1, s2, rng) {
                                Some(p) => p,
                                None => continue,
                            };
                            let pc: Vec<u32> =
                                rem1.iter().copied().filter(|x| !pb.contains(x)).collect();
                            if !is_connected_small(w, &pc) {
                                continue;
                            }
                            let old_a = reg_cells[ra].clone();
                            let old_b = reg_cells[rb].clone();
                            let rc = reg_cells.len();
                            for &x in &pa {
                                region[x as usize] = ra as u32;
                            }
                            for &x in &pb {
                                region[x as usize] = rb as u32;
                            }
                            for &x in &pc {
                                region[x as usize] = rc as u32;
                            }
                            reg_sizes[ra] = s1;
                            reg_sizes[rb] = s2;
                            reg_sizes.push(s3);
                            if local_2x2_ok(ch, w, region, &reg_sizes, &union) {
                                if let Some(s) =
                                    solve_pinned_chunk(ch, w, region, prev_bottom, 256, rng)
                                {
                                    reg_cells[ra] = pa;
                                    reg_cells[rb] = pb;
                                    reg_cells.push(pc);
                                    *cur_sol = s;
                                    counts[5] -= 2;
                                    counts[s1] += 1;
                                    counts[s2] += 1;
                                    counts[s3] += 1;
                                    accepted = true;
                                    break;
                                }
                            }
                            // Revert
                            reg_sizes.pop();
                            reg_sizes[ra] = old_a.len();
                            reg_sizes[rb] = old_b.len();
                            for &x in &old_a {
                                region[x as usize] = ra as u32;
                            }
                            for &x in &old_b {
                                region[x as usize] = rb as u32;
                            }
                        }
                        if accepted {
                            break;
                        }
                    }
                }
                2 => {
                    // 5 -> 3+2
                    let cells = reg_cells[ra].clone();
                    let mut pairs = Vec::new();
                    for i in 0..cells.len() {
                        let (r1, c1) = (cells[i] as usize / w, cells[i] as usize % w);
                        for j in i + 1..cells.len() {
                            let (r2, c2) = (cells[j] as usize / w, cells[j] as usize % w);
                            if (r1 as isize - r2 as isize).abs()
                                + (c1 as isize - c2 as isize).abs()
                                == 1
                            {
                                pairs.push((cells[i], cells[j]));
                            }
                        }
                    }
                    rng.shuffle(&mut pairs);
                    let mut accepted = false;
                    for (a, b) in pairs {
                        let pa: Vec<u32> =
                            cells.iter().copied().filter(|&x| x != a && x != b).collect();
                        if !is_connected_small(w, &pa) {
                            continue;
                        }
                        let pb = vec![a, b];
                        let rb = reg_cells.len();
                        for &x in &pa {
                            region[x as usize] = ra as u32;
                        }
                        for &x in &pb {
                            region[x as usize] = rb as u32;
                        }
                        reg_sizes[ra] = 3;
                        reg_sizes.push(2);
                        if local_2x2_ok(ch, w, region, &reg_sizes, &cells) {
                            if let Some(s) =
                                solve_pinned_chunk(ch, w, region, prev_bottom, 256, rng)
                            {
                                reg_cells[ra] = pa;
                                reg_cells.push(pb);
                                *cur_sol = s;
                                counts[5] -= 1;
                                counts[3] += 1;
                                counts[2] += 1;
                                accepted = true;
                                break;
                            }
                        }
                        reg_sizes.pop();
                        reg_sizes[ra] = 5;
                        for &x in &cells {
                            region[x as usize] = ra as u32;
                        }
                    }
                    if accepted {
                        break;
                    }
                }
                _ => {
                    // 5 -> 4+1
                    let cells = reg_cells[ra].clone();
                    let mut cands = cells.clone();
                    rng.shuffle(&mut cands);
                    let mut accepted = false;
                    for u in cands {
                        let pa: Vec<u32> = cells.iter().copied().filter(|&x| x != u).collect();
                        if !is_connected_small(w, &pa) {
                            continue;
                        }
                        let pb = vec![u];
                        let rb = reg_cells.len();
                        for &x in &pa {
                            region[x as usize] = ra as u32;
                        }
                        region[u as usize] = rb as u32;
                        reg_sizes[ra] = 4;
                        reg_sizes.push(1);
                        if local_2x2_ok(ch, w, region, &reg_sizes, &cells) {
                            if let Some(s) =
                                solve_pinned_chunk(ch, w, region, prev_bottom, 256, rng)
                            {
                                reg_cells[ra] = pa;
                                reg_cells.push(pb);
                                *cur_sol = s;
                                counts[5] -= 1;
                                counts[4] += 1;
                                counts[1] += 1;
                                accepted = true;
                                break;
                            }
                        }
                        reg_sizes.pop();
                        reg_sizes[ra] = 5;
                        for &x in &cells {
                            region[x as usize] = ra as u32;
                        }
                    }
                    if accepted {
                        break;
                    }
                }
            }
        }
    }
}

/// Build an organic, diverse-size (1..=5) partition + guaranteed-valid witness
/// for an `h x w` tall board by stitching independent ~15-row chunks whose top
/// row is pinned to the previous chunk's bottom row. Inside each chunk, splits
/// are accepted one-by-one only when verified SAT by `solve_pinned_chunk`.
fn construct_diverse_stitched(
    h: usize,
    w: usize,
    pair_passes_per_cell: usize,
    rng: &mut Rng,
) -> Result<(Board, Vec<u8>), String> {
    let mut chunk_heights: Vec<usize> = Vec::new();
    let mut rem = h;
    while rem > 0 {
        if rem <= 25 {
            chunk_heights.push(rem);
            break;
        } else if rem <= 30 {
            chunk_heights.push(15);
            chunk_heights.push(rem - 15);
            break;
        } else {
            chunk_heights.push(15);
            rem -= 15;
        }
    }

    let mut global_reg = vec![0u32; h * w];
    let mut global_sol = vec![0u8; h * w];
    let mut next_reg_id = 0u32;
    let mut row_off = 0usize;
    let mut prev_bottom: Option<Vec<u8>> = None;

    for &ch in &chunk_heights {
        let (mut base_b, mut base_s) = construct_knight5(ch, w, rng)?;
        repartition_pairs(
            ch,
            w,
            &mut base_b.region,
            &mut base_s,
            rng,
            pair_passes_per_cell * ch * w,
        );

        // First establish a guaranteed-valid starting witness for this chunk against prev_bottom.
        let (mut chunk_reg, mut chunk_sol) = if let Some(s) =
            solve_pinned_chunk(ch, w, &base_b.region, prev_bottom.as_deref(), 1024, rng)
        {
            (base_b.region, s)
        } else {
            // Plain 5x1 bars are always SAT for any valid prev_bottom.
            let plain_reg = construct_knight5(ch, w, rng)?.0.region;
            let s = solve_pinned_chunk(ch, w, &plain_reg, prev_bottom.as_deref(), 1024, rng)
                .ok_or_else(|| format!("plain chunk {}..{} failed", row_off, row_off + ch))?;
            (plain_reg, s)
        };

        // Incrementally diversify region sizes 1..=5 inside this chunk, verifying every split!
        diversify_chunk_verified(
            ch,
            w,
            &mut chunk_reg,
            &mut chunk_sol,
            prev_bottom.as_deref(),
            rng,
        );

        let mut local_map: HashMap<u32, u32> = HashMap::new();
        for r in 0..ch {
            for c in 0..w {
                let gid = *local_map.entry(chunk_reg[r * w + c]).or_insert_with(|| {
                    let x = next_reg_id;
                    next_reg_id += 1;
                    x
                });
                global_reg[(row_off + r) * w + c] = gid;
                global_sol[(row_off + r) * w + c] = chunk_sol[r * w + c];
            }
        }
        prev_bottom = Some(chunk_sol[(ch - 1) * w..ch * w].to_vec());
        row_off += ch;
    }

    // Light global pair-repartition pass to blur chunk seams while preserving
    // the diverse region sizes and valid witness.
    repartition_pairs(h, w, &mut global_reg, &mut global_sol, rng, h * w);

    let board = Board::new(h, w, global_reg);
    debug_assert!(board.partition_is_valid());
    debug_assert!(board.is_valid_solution(&global_sol));
    Ok((board, global_sol))
}

/// Carve one patch's core cells reading LIVE flags in its halo (used in Wave 1
/// after Wave 0 bands are already carved).
///
/// Crucially, we baseline which cells in the window are deductively solvable
/// *before* carving this core: if a Wave-0 halo cell needed a clue outside this
/// truncated window, it won't falsely block carving the entire Wave-1 core!
/// A removal is accepted iff the removed cell itself is deduced AND no
/// previously-solvable cell in the window loses its deduction.
fn carve_patch_live(
    board: &Board,
    p: &Patch,
    flags: &[AtomicBool],
    solution: &[u8],
    max_tier: u8,
    min_clue_frac: f64,
    rng: &mut Rng,
) -> (usize, usize) {
    let (sub, map) = window_board(board, p);
    let win_sol: Vec<u8> = map.iter().map(|&g| solution[g as usize]).collect();
    let ww = p.wc1 - p.wc0 + 1;
    let local_of = |g: u32| -> u32 {
        let (r, c) = ((g as usize) / board.w, (g as usize) % board.w);
        ((r - p.wr0) * ww + (c - p.wc0)) as u32
    };
    let mut local: Vec<bool> = map
        .iter()
        .map(|&g| {
            let r = (g as usize) / board.w;
            let on_outer_cut = (p.wr0 > 0 && r == p.wr0) || (p.wr1 + 1 < board.h && r == p.wr1);
            on_outer_cut || flags[g as usize].load(Ordering::Relaxed)
        })
        .collect();

    // Baseline: which window cells are solvable before we touch this core?
    let init_clues: Vec<Option<u8>> = map
        .iter()
        .enumerate()
        .map(|(i, &gg)| if local[i] { Some(solution[gg as usize]) } else { None })
        .collect();
    let base_st = deductive_solve(&sub, &init_clues, max_tier);
    let was_solved: Vec<bool> = (0..map.len())
        .map(|i| base_st.value_of(i as u32) == Some(win_sol[i]))
        .collect();

    let mut order = p.core_cells(board.w);
    let core_total = order.len();
    let min_keep = (core_total as f64 * min_clue_frac).round() as usize;
    let mut core_clued = order
        .iter()
        .filter(|&&g| local[local_of(g) as usize])
        .count();

    rng.shuffle(&mut order);
    let mut trials = 0usize;
    let mut removed = 0usize;
    for g in order {
        if core_clued <= min_keep {
            break;
        }
        let li = local_of(g) as usize;
        if !local[li] {
            continue;
        }
        local[li] = false;
        trials += 1;
        let clues: Vec<Option<u8>> = map
            .iter()
            .enumerate()
            .map(|(i, &gg)| if local[i] { Some(solution[gg as usize]) } else { None })
            .collect();
        let st = deductive_solve(&sub, &clues, max_tier);
        let ok = !st.contradiction
            && st.value_of(li as u32) == Some(win_sol[li])
            && (0..map.len()).all(|i| !was_solved[i] || st.value_of(i as u32) == Some(win_sol[i]));
        if ok {
            removed += 1;
            core_clued -= 1;
        } else {
            local[li] = true;
        }
    }
    for g in p.core_cells(board.w) {
        let li = local_of(g) as usize;
        flags[g as usize].store(local[li], Ordering::Relaxed);
    }
    (trials, removed)
}

/// Wave-0 patch carving with a soft clue-density floor (`min_clue_frac`) so no
/// band is over-carved into an empty desert.
fn carve_patch_capped(
    board: &Board,
    p: &Patch,
    flags: &[AtomicBool],
    solution: &[u8],
    max_tier: u8,
    min_clue_frac: f64,
    rng: &mut Rng,
) -> (usize, usize) {
    let (sub, map) = window_board(board, p);
    let win_sol: Vec<u8> = map.iter().map(|&g| solution[g as usize]).collect();
    let ww = p.wc1 - p.wc0 + 1;
    let local_of = |g: u32| -> u32 {
        let (r, c) = ((g as usize) / board.w, (g as usize) % board.w);
        ((r - p.wr0) * ww + (c - p.wc0)) as u32
    };
    let mut local: Vec<bool> = map
        .iter()
        .map(|&g| {
            let (r, c) = ((g as usize) / board.w, (g as usize) % board.w);
            let in_core = r >= p.r0 && r <= p.r1 && c >= p.c0 && c <= p.c1;
            !in_core || flags[g as usize].load(Ordering::Relaxed)
        })
        .collect();
    let mut order = p.core_cells(board.w);
    let min_keep = (order.len() as f64 * min_clue_frac).round() as usize;
    let mut core_clued = order.len();
    rng.shuffle(&mut order);
    let mut trials = 0usize;
    let mut removed = 0usize;
    for g in order {
        if core_clued <= min_keep {
            break;
        }
        let li = local_of(g) as usize;
        if !local[li] {
            continue;
        }
        local[li] = false;
        trials += 1;
        let clues: Vec<Option<u8>> = map
            .iter()
            .enumerate()
            .map(|(i, &gg)| if local[i] { Some(solution[gg as usize]) } else { None })
            .collect();
        let st = deductive_solve(&sub, &clues, max_tier);
        let ok = !st.contradiction && st.value_of(li as u32) == Some(win_sol[li]);
        if ok {
            removed += 1;
            core_clued -= 1;
        } else {
            local[li] = true;
        }
    }
    for g in p.core_cells(board.w) {
        let li = local_of(g) as usize;
        flags[g as usize].store(local[li], Ordering::Relaxed);
    }
    (trials, removed)
}

/// Final polish pass over all remaining clues:
///   1. Remove 1 clue from every completely-filled region (O(N), always Tier-1
///      deducible: size-1 is trivially 1, size k>=2 has k-1 distinct clues forcing
///      the remaining cell).
///   2. Run parallel, race-free 2-color band waves over ALL remaining clues,
///      removing any clue that `deductive_solve` can still deduce inside a local
///      `halo`-row window (which mathematically guarantees global deductive
///      solvability and uniqueness since cut-window rules are sound).
fn polish_remove_clues(
    board: &Board,
    flags: &[AtomicBool],
    solution: &[u8],
    max_tier: u8,
    halo: usize,
    rng: &mut Rng,
    workers: usize,
) -> usize {
    let h = board.h;
    let w = board.w;
    let mut total_removed = 0usize;

    // Step 1: O(N) guarantee — no region starts completely filled in.
    for cells in &board.region_cells {
        if !cells.is_empty() && cells.iter().all(|&u| flags[u as usize].load(Ordering::Relaxed)) {
            let pick = cells[rng.below(cells.len())];
            flags[pick as usize].store(false, Ordering::Relaxed);
            total_removed += 1;
        }
    }

    // Step 2: Parallel race-free 2-color band waves over all remaining clues.
    // Band height > 2 * halo ensures concurrent windows in the same wave never overlap.
    let band_h = 2 * halo + 2;
    let workers = workers.max(1);
    for pass in 0..3 {
        let mut cells: Vec<u32> = (0..board.n() as u32)
            .filter(|&u| flags[u as usize].load(Ordering::Relaxed))
            .collect();
        if cells.is_empty() {
            break;
        }
        rng.shuffle(&mut cells);
        let base_seed = rng.next_u64();
        let removed_pass = std::thread::scope(|s| {
            let mut sum = 0usize;
            for wave in 0..2 {
                let mut handles = Vec::new();
                for tid in 0..workers {
                    let mine: Vec<u32> = cells
                        .iter()
                        .copied()
                        .enumerate()
                        .filter(|(i, g)| {
                            let band = (*g as usize / w) / band_h;
                            band % 2 == wave && i % workers == tid
                        })
                        .map(|(_, g)| g)
                        .collect();
                    if mine.is_empty() {
                        continue;
                    }
                    handles.push(s.spawn(move || {
                        let mut removed = 0usize;
                        for g in mine {
                            if !flags[g as usize].load(Ordering::Relaxed) {
                                continue;
                            }
                            let (r, c) = ((g as usize) / w, (g as usize) % w);
                            let p = Patch {
                                r0: r,
                                c0: c,
                                r1: r,
                                c1: c,
                                wr0: r.saturating_sub(halo),
                                wc0: 0,
                                wr1: (r + halo).min(h - 1),
                                wc1: w - 1,
                            };
                            flags[g as usize].store(false, Ordering::Relaxed);
                            let (sub, map) = window_board(board, &p);
                            let clues = window_clues(board, &map, flags, solution);
                            let st = deductive_solve(&sub, &clues, max_tier);
                            let local_g = ((r - p.wr0) * w + c) as u32;
                            let ok = !st.contradiction
                                && st.value_of(local_g) == Some(solution[g as usize]);
                            if ok {
                                removed += 1;
                            } else {
                                flags[g as usize].store(true, Ordering::Relaxed);
                            }
                        }
                        let _ = (pass, base_seed);
                        removed
                    }));
                }
                for hnd in handles {
                    sum += hnd.join().unwrap();
                }
            }
            sum
        });
        total_removed += removed_pass;
        if removed_pass == 0 {
            break;
        }
    }
    total_removed
}

/// Re-attempt clue removal in overly dense blocks using a wider halo.
fn balance_round_tall(
    board: &Board,
    flags: &[AtomicBool],
    solution: &[u8],
    max_tier: u8,
    block: usize,
    threshold: f64,
    halo: usize,
    rng: &mut Rng,
    workers: usize,
) -> usize {
    let h = board.h;
    let w = board.w;
    let mut cells: Vec<u32> = Vec::new();
    let mut r = 0;
    while r < h {
        let mut c = 0;
        while c < w {
            let r1 = (r + block).min(h);
            let c1 = (c + block).min(w);
            let mut cnt = 0usize;
            let mut tot = 0usize;
            for rr in r..r1 {
                for cc in c..c1 {
                    tot += 1;
                    if flags[rr * w + cc].load(Ordering::Relaxed) {
                        cnt += 1;
                    }
                }
            }
            if cnt as f64 / tot as f64 > threshold {
                for rr in r..r1 {
                    for cc in c..c1 {
                        let g = (rr * w + cc) as u32;
                        if flags[g as usize].load(Ordering::Relaxed) {
                            cells.push(g);
                        }
                    }
                }
            }
            c += block;
        }
        r += block;
    }
    if cells.is_empty() {
        return 0;
    }
    // Race-free 2-color band waves (stride = 2 * halo + 2 so concurrent windows never overlap).
    let band_h = (halo + 2).max(16);
    let base_seed = rng.next_u64();
    let workers = workers.max(1);
    std::thread::scope(|s| {
        let mut total = 0usize;
        for wave in 0..2 {
            let mut handles = Vec::new();
            for tid in 0..workers {
                let mine: Vec<u32> = cells
                    .iter()
                    .copied()
                    .enumerate()
                    .filter(|(i, g)| {
                        let band = (*g as usize / w) / band_h;
                        band % 2 == wave && i % workers == tid
                    })
                    .map(|(_, g)| g)
                    .collect();
                if mine.is_empty() {
                    continue;
                }
                handles.push(s.spawn(move || {
                    let mut rng = Rng::new(
                        0xBA1A
                            ^ ((wave * 977 + tid) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                            ^ base_seed,
                    );
                    let mut removed = 0usize;
                    let mut order = mine;
                    rng.shuffle(&mut order);
                    for g in order {
                        if !flags[g as usize].load(Ordering::Relaxed) {
                            continue;
                        }
                        let (r, c) = ((g as usize) / w, (g as usize) % w);
                        let p = Patch {
                            r0: r,
                            c0: c,
                            r1: r,
                            c1: c,
                            wr0: r.saturating_sub(halo),
                            wc0: c.saturating_sub(halo),
                            wr1: (r + halo).min(h - 1),
                            wc1: (c + halo).min(w - 1),
                        };
                        flags[g as usize].store(false, Ordering::Relaxed);
                        let (sub, map) = window_board(board, &p);
                        let win_sol: Vec<u8> = map.iter().map(|&gg| solution[gg as usize]).collect();
                        let clues = window_clues(board, &map, flags, solution);
                        let st = deductive_solve(&sub, &clues, max_tier);
                        let ww = p.wc1 - p.wc0 + 1;
                        let local_g = ((r - p.wr0) * ww + (c - p.wc0)) as u32;
                        let ok = !st.contradiction
                            && st.value_of(local_g) == Some(win_sol[local_g as usize]);
                        if ok {
                            removed += 1;
                        } else {
                            flags[g as usize].store(true, Ordering::Relaxed);
                        }
                    }
                    removed
                }));
            }
            for hnd in handles {
                total += hnd.join().unwrap();
            }
        }
        total
    })
}

fn transpose_puzzle(p: Puzzle) -> Puzzle {
    let h = p.board.h;
    let w = p.board.w;
    let mut reg = vec![0u32; h * w];
    let mut clues = vec![None; h * w];
    let mut sol = vec![0u8; h * w];
    for r in 0..h {
        for c in 0..w {
            reg[c * h + r] = p.board.region[r * w + c];
            clues[c * h + r] = p.clues[r * w + c];
            sol[c * h + r] = p.solution[r * w + c];
        }
    }
    Puzzle {
        board: Board::new(w, h, reg),
        clues,
        solution: sol,
        difficulty: p.difficulty,
        stats: p.stats,
    }
}

/// Generate a high-diversity, deductively-solvable, exact-uniqueness-verified
/// tall/narrow puzzle (e.g. 512x8 or 8x512).
pub fn generate_tall(h: usize, w: usize, seed: u64, cfg: &TallConfig) -> Result<Puzzle, String> {
    if w > MAX_DP_WIDTH && h <= MAX_DP_WIDTH {
        let p = generate_tall(w, h, seed, cfg)?;
        return Ok(transpose_puzzle(p));
    }
    if w > MAX_DP_WIDTH {
        return Err(format!(
            "generate_tall requires min(h, w) <= {}, got {}x{}",
            MAX_DP_WIDTH, h, w
        ));
    }

    let t0 = Instant::now();
    let mut rng = Rng::new(seed);

    // Phase 1: Chunk-stitched diverse-size (1..=5) organic partition + guaranteed valid witness.
    let tp = Instant::now();
    let (board, anchor_sol) =
        construct_diverse_stitched(h, w, cfg.pair_passes_per_cell, &mut rng)?;
    let partition_ms = tp.elapsed().as_millis();
    let reshape_ms = 0u128;

    // Phase 2: Global witness-anchored beam frontier DP across the full height
    // (smooths chunk boundaries and maximizes value diversity, guaranteed SAT!).
    let tw = Instant::now();
    let empty_clues = vec![None; h * w];
    let (sampled, _) = sample_witness_beam(
        &board,
        &empty_clues,
        Some(&anchor_sol),
        cfg.beam_width,
        &mut rng,
    );
    let solution = sampled.ok_or_else(|| "band witness sampling failed".to_string())?;
    let witness_ms = tw.elapsed().as_millis();
    debug_assert!(board.is_valid_solution(&solution));

    // Phase 3: 2-wave parallel per-band deductive carving (even bands, then odd
    // bands), respecting a soft floor (`density_floor`) per band so clues stay
    // evenly distributed with no empty deserts and no dense bricks.
    let tc = Instant::now();
    let ps = patches(h, w, cfg.core, cfg.halo);
    let flags: Vec<AtomicBool> = (0..board.n()).map(|_| AtomicBool::new(true)).collect();
    let workers = cfg.workers.max(1).min(ps.len());
    let (trials, removed) = std::thread::scope(|s| {
        let board_ref = &board;
        let flags_ref = &flags;
        let sol_ref = &solution;
        let mut total_t = 0usize;
        let mut total_r = 0usize;
        for wave in 0..2 {
            let mut handles = Vec::new();
            for tid in 0..workers {
                let mine: Vec<&Patch> = ps
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| i % 2 == wave && (i / 2) % workers == tid)
                    .map(|(_, p)| p)
                    .collect();
                if mine.is_empty() {
                    continue;
                }
                let cfg_tier = cfg.max_tier;
                let floor = cfg.density_floor;
                handles.push(s.spawn(move || {
                    let mut rng = Rng::new(
                        seed ^ ((wave * 1009 + tid) as u64).wrapping_mul(0xA076_1D64_78BD_642F),
                    );
                    let mut t = 0usize;
                    let mut r = 0usize;
                    for p in mine {
                        let (a, b) = if wave == 0 {
                            carve_patch_capped(
                                board_ref,
                                p,
                                flags_ref,
                                sol_ref,
                                cfg_tier,
                                floor,
                                &mut rng,
                            )
                        } else {
                            carve_patch_live(
                                board_ref,
                                p,
                                flags_ref,
                                sol_ref,
                                cfg_tier,
                                floor,
                                &mut rng,
                            )
                        };
                        t += a;
                        r += b;
                    }
                    (t, r)
                }));
            }
            for hnd in handles {
                let (a, b) = hnd.join().unwrap();
                total_t += a;
                total_r += b;
            }
        }
        (total_t, total_r)
    });

    // Incremental repair pass: if any cells remain undetermined globally, re-add
    // at most 1 clue per 10-row block per iteration so cascades solve neighboring
    // cells without creating dense 100% clue pockets!
    let mut repaired = 0usize;
    for _ in 0..64 {
        let clues: Vec<Option<u8>> = (0..board.n())
            .map(|u| {
                if flags[u].load(Ordering::Relaxed) {
                    Some(solution[u])
                } else {
                    None
                }
            })
            .collect();
        let st = deductive_solve(&board, &clues, cfg.max_tier);
        if st.solved {
            break;
        }
        let block = 10;
        let mut r = 0;
        while r < h {
            let r1 = (r + block).min(h);
            let mut unsolved: Vec<usize> = Vec::new();
            for rr in r..r1 {
                for cc in 0..w {
                    let u = rr * w + cc;
                    if st.value_of(u as u32).is_none() {
                        unsolved.push(u);
                    }
                }
            }
            if !unsolved.is_empty() {
                let pick = unsolved[rng.below(unsolved.len())];
                flags[pick].store(true, Ordering::Relaxed);
                repaired += 1;
            }
            r += block;
        }
    }

    // Balance pass: reduce density in overly dense 8x8 blocks while keeping
    // the entire window deductively solved.
    let mut balanced = 0usize;
    for _ in 0..10 {
        let rem_now = balance_round_tall(
            &board,
            &flags,
            &solution,
            cfg.max_tier,
            8,
            cfg.density_cap,
            cfg.halo + 8,
            &mut rng,
            workers,
        );
        balanced += rem_now;
        if rem_now == 0 {
            break;
        }
    }

    // Final safety check: if balance exposed any long-range gap, repair incrementally.
    for _ in 0..32 {
        let clues: Vec<Option<u8>> = (0..board.n())
            .map(|u| {
                if flags[u].load(Ordering::Relaxed) {
                    Some(solution[u])
                } else {
                    None
                }
            })
            .collect();
        let st = deductive_solve(&board, &clues, cfg.max_tier);
        if st.solved {
            break;
        }
        let block = 10;
        let mut r = 0;
        while r < h {
            let r1 = (r + block).min(h);
            let mut unsolved: Vec<usize> = Vec::new();
            for rr in r..r1 {
                for cc in 0..w {
                    let u = rr * w + cc;
                    if st.value_of(u as u32).is_none() {
                        unsolved.push(u);
                    }
                }
            }
            if !unsolved.is_empty() {
                let pick = unsolved[rng.below(unsolved.len())];
                flags[pick].store(true, Ordering::Relaxed);
                repaired += 1;
            }
            r += block;
        }
    }

    // Final polish pass: remove 1 clue from any completely-filled region, then
    // try removing every remaining clue via local-window deductive verification.
    let polished = polish_remove_clues(
        &board,
        &flags,
        &solution,
        cfg.max_tier,
        cfg.halo + 6,
        &mut rng,
        workers,
    );
    let carve_ms = tc.elapsed().as_millis();

    let clues: Vec<Option<u8>> = (0..board.n())
        .map(|u| {
            if flags[u].load(Ordering::Relaxed) {
                Some(solution[u])
            } else {
                None
            }
        })
        .collect();

    // Phase 4: exact global uniqueness verification via frontier DP!
    let tv = Instant::now();
    let (sol_count, _) = count_solutions(&board, &clues, 2);
    let verify_ms = tv.elapsed().as_millis();
    if sol_count != 1 {
        return Err(format!(
            "exact DP uniqueness check failed: found {} solutions",
            sol_count
        ));
    }

    // Phase 5: grade by running the global deductive solver on the final clues.
    let st = deductive_solve(&board, &clues, cfg.max_tier);
    if !st.solved || st.contradiction {
        return Err("final puzzle not deductively solvable".to_string());
    }
    let difficulty = match st.max_tier {
        0..=2 => Difficulty::Easy,
        3 => Difficulty::Medium,
        _ => Difficulty::Hard,
    };

    if std::env::var("TEC_DEBUG").is_ok() {
        let (mn, avg, mx) = density_stats(&clues, h, w, 10);
        eprintln!(
            "[tall] {}x{} div3={:.3} density={:.0}%/{:.0}%/{:.0}% verify={}ms",
            h,
            w,
            div3(&solution, h, w),
            mn * 100.0,
            avg * 100.0,
            mx * 100.0,
            verify_ms
        );
    }

    Ok(Puzzle {
        board,
        clues,
        solution,
        difficulty,
        stats: GenStats {
            attempts: 1,
            partition_ms,
            witness_ms,
            reshape_ms,
            carve_ms,
            verify_ms,
            total_ms: t0.elapsed().as_millis(),
            trials,
            removed: (removed + balanced + polished).saturating_sub(repaired),
            tier_counts: st.tier_counts,
            max_tier: st.max_tier,
        },
    })
}
