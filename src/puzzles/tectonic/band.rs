//! Frontier / transfer-matrix DP over rows for bounded-width boards (w <= 16,
//! or h <= 16 via automatic transpose).
//!
//! After assigning rows 0..=r, the only information needed to extend to rows
//! r+1..h is:
//!   - the values assigned in row r (3 bits per cell, 0..5 for values 1..=5)
//!   - for each region crossing the r | r+1 boundary, the 5-bit mask of values
//!     already used in rows 0..=r.
//!
//! Since every 4-connected region crossing r | r+1 must have at least one cell
//! in row r, there are at most w open regions. Packing both into a single u128
//! uses at most 8*w <= 128 bits (zero heap allocation per state).
//!
//! Supports:
//!   - `count_solutions`: exact solution count (capped at `cap`, e.g. 2 for
//!     uniqueness verification), O(max_states) memory.
//!   - `sample_witness`: exact uniform random solution sampling via normalized
//!     backward weights (overflow-safe for arbitrary height h).

use super::model::{init_domains, propagate, Board};
use super::rng::Rng;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

pub const MAX_DP_WIDTH: usize = 16;

#[derive(Default)]
struct FxHasher {
    hash: u64,
}

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.hash = (self.hash.rotate_left(5) ^ (b as u64)).wrapping_mul(0x517cc1b727220a95);
        }
    }

    #[inline]
    fn write_u128(&mut self, i: u128) {
        let lo = i as u64;
        let hi = (i >> 64) as u64;
        self.hash = (self.hash.rotate_left(5) ^ lo).wrapping_mul(0x517cc1b727220a95);
        self.hash = (self.hash.rotate_left(5) ^ hi).wrapping_mul(0x517cc1b727220a95);
    }
}

type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
type FxSet<K> = HashSet<K, BuildHasherDefault<FxHasher>>;

#[derive(Clone, Copy, Debug, Default)]
pub struct BandStats {
    pub layers: usize,
    pub max_states: usize,
    pub total_states: usize,
    pub aborted: bool,
}

#[derive(Clone, Copy)]
enum OpenSrc {
    FromLocal(usize),
    FromPrev(usize),
}

struct RowPlan {
    /// Distinct regions appearing in this row.
    n_local: usize,
    /// For each column c, index into local regions of this row.
    cell_local_reg: [usize; MAX_DP_WIDTH],
    /// For each local region lr, index into previous row's open_after (if it
    /// was already open across r-1 | r).
    local_from_prev: [Option<usize>; MAX_DP_WIDTH],
    /// Regions open across r | r+1, and where their mask comes from.
    n_open_after: usize,
    open_after_src: [OpenSrc; MAX_DP_WIDTH],
    /// Number of open regions entering this row (from r-1 | r).
    n_open_before: usize,
    /// For lookahead into row r+1: for each col c in row r+1, index in
    /// open_after[r] if cell (r+1, c)'s region is open across r | r+1.
    next_cell_open_idx: [Option<usize>; MAX_DP_WIDTH],
}

struct BandPlan {
    h: usize,
    w: usize,
    rows: Vec<RowPlan>,
    allowed: Vec<u8>,
}

impl BandPlan {
    fn build(board: &Board, clues: &[Option<u8>]) -> Option<Self> {
        let h = board.h;
        let w = board.w;
        assert!(w >= 1 && w <= MAX_DP_WIDTH, "band DP requires 1 <= w <= {}", MAX_DP_WIDTH);
        assert_eq!(clues.len(), h * w);

        // Exact singleton propagation from clues to tighten cell domains.
        let mut domains = init_domains(board, clues);
        let mut stack: Vec<u32> = (0..board.n())
            .filter(|&u| domains[u].count_ones() == 1)
            .map(|u| u as u32)
            .collect();
        if !propagate(board, &mut domains, &mut stack) {
            return None;
        }

        let n_regs = board.region_size.len();
        let mut min_row = vec![usize::MAX; n_regs];
        let mut max_row = vec![0usize; n_regs];
        for r in 0..h {
            for c in 0..w {
                let reg = board.region[r * w + c] as usize;
                if r < min_row[reg] {
                    min_row[reg] = r;
                }
                if r > max_row[reg] {
                    max_row[reg] = r;
                }
            }
        }

        // Open regions across cut r | r+1.
        let mut open_after: Vec<Vec<u32>> = vec![Vec::new(); h];
        for reg in 0..n_regs {
            if min_row[reg] <= max_row[reg] && min_row[reg] != usize::MAX {
                for r in min_row[reg]..max_row[reg] {
                    open_after[r].push(reg as u32);
                }
            }
        }
        for r in 0..h {
            assert!(
                open_after[r].len() <= MAX_DP_WIDTH,
                "row {} has {} open regions (> {})",
                r,
                open_after[r].len(),
                MAX_DP_WIDTH
            );
        }

        let mut rows = Vec::with_capacity(h);
        for r in 0..h {
            let prev_open: &[u32] = if r == 0 { &[] } else { &open_after[r - 1] };
            let cur_open: &[u32] = &open_after[r];

            let mut local_regs: Vec<u32> = Vec::with_capacity(w);
            let mut cell_local_reg = [0usize; MAX_DP_WIDTH];
            for c in 0..w {
                let reg = board.region[r * w + c];
                let lr = match local_regs.iter().position(|&x| x == reg) {
                    Some(idx) => idx,
                    None => {
                        let idx = local_regs.len();
                        local_regs.push(reg);
                        idx
                    }
                };
                cell_local_reg[c] = lr;
            }

            let mut local_from_prev = [None; MAX_DP_WIDTH];
            for (lr, &reg) in local_regs.iter().enumerate() {
                local_from_prev[lr] = prev_open.iter().position(|&x| x == reg);
            }

            let mut open_after_src = [OpenSrc::FromLocal(0); MAX_DP_WIDTH];
            for (oi, &reg) in cur_open.iter().enumerate() {
                if let Some(lr) = local_regs.iter().position(|&x| x == reg) {
                    open_after_src[oi] = OpenSrc::FromLocal(lr);
                } else if let Some(pi) = prev_open.iter().position(|&x| x == reg) {
                    open_after_src[oi] = OpenSrc::FromPrev(pi);
                } else {
                    unreachable!("open region {} must come from local or prev", reg);
                }
            }

            let mut next_cell_open_idx = [None; MAX_DP_WIDTH];
            if r + 1 < h {
                for c in 0..w {
                    let reg = board.region[(r + 1) * w + c];
                    next_cell_open_idx[c] = cur_open.iter().position(|&x| x == reg);
                }
            }

            rows.push(RowPlan {
                n_local: local_regs.len(),
                cell_local_reg,
                local_from_prev,
                n_open_after: cur_open.len(),
                open_after_src,
                n_open_before: prev_open.len(),
                next_cell_open_idx,
            });
        }

        Some(BandPlan {
            h,
            w,
            rows,
            allowed: domains,
        })
    }

    /// Enumerate all valid transitions from `prev_key` (row r-1; ignored when r==0)
    /// to row `r`, calling `cb(next_key, &cur_row[..w])` for each valid row assignment.
    /// `cur_row` stores 0-based values (0..5 representing 1..=5).
    #[inline]
    fn for_each_transition<F>(&self, r: usize, prev_key: u128, mut cb: F)
    where
        F: FnMut(u128, &[u8]),
    {
        let w = self.w;
        let rp = &self.rows[r];

        let mut prev_row = [0u8; MAX_DP_WIDTH];
        let mut prev_masks = [0u8; MAX_DP_WIDTH];
        if r > 0 {
            for c in 0..w {
                prev_row[c] = ((prev_key >> (3 * c)) & 0x7) as u8;
            }
            let base = 3 * w;
            for i in 0..rp.n_open_before {
                prev_masks[i] = ((prev_key >> (base + 5 * i)) & 0x1f) as u8;
            }
        }

        let mut local_masks = [0u8; MAX_DP_WIDTH];
        for lr in 0..rp.n_local {
            if let Some(pi) = rp.local_from_prev[lr] {
                local_masks[lr] = prev_masks[pi];
            }
        }

        // Precompute per-column allowed masks factoring in row r-1 King neighbors.
        let row_off = r * w;
        let mut col_allowed = [0u8; MAX_DP_WIDTH];
        for c in 0..w {
            let mut m = self.allowed[row_off + c];
            if r > 0 {
                m &= !(1u8 << prev_row[c]);
                if c > 0 {
                    m &= !(1u8 << prev_row[c - 1]);
                }
                if c + 1 < w {
                    m &= !(1u8 << prev_row[c + 1]);
                }
            }
            if m == 0 {
                return;
            }
            col_allowed[c] = m;
        }

        let mut cur_row = [0u8; MAX_DP_WIDTH];
        let has_next_row = r + 1 < self.h;
        let next_row_off = (r + 1) * w;

        // Iterative DFS over columns 0..w (avoids recursive closure issues & is fast).
        let mut avail_stack = [0u8; MAX_DP_WIDTH];
        let mut chosen_bit = [0u8; MAX_DP_WIDTH];
        let mut c = 0usize;
        avail_stack[0] = col_allowed[0] & !local_masks[rp.cell_local_reg[0]];

        loop {
            let avail = avail_stack[c];
            if avail == 0 {
                if c == 0 {
                    break;
                }
                c -= 1;
                // Undo previous choice at c.
                local_masks[rp.cell_local_reg[c]] &= !chosen_bit[c];
                continue;
            }
            let v = avail.trailing_zeros() as u8;
            let bit = 1u8 << v;
            avail_stack[c] = avail & !bit;
            cur_row[c] = v;
            chosen_bit[c] = bit;
            let lr = rp.cell_local_reg[c];
            local_masks[lr] |= bit;

            if c + 1 == w {
                // Pack open masks for row r | r+1 and run 1-row lookahead pruning.
                let mut next_masks = [0u8; MAX_DP_WIDTH];
                for oi in 0..rp.n_open_after {
                    next_masks[oi] = match rp.open_after_src[oi] {
                        OpenSrc::FromLocal(l) => local_masks[l],
                        OpenSrc::FromPrev(p) => prev_masks[p],
                    };
                }

                let mut dead = false;
                if has_next_row {
                    for nc in 0..w {
                        let mut nm = self.allowed[next_row_off + nc];
                        nm &= !(1u8 << cur_row[nc]);
                        if nc > 0 {
                            nm &= !(1u8 << cur_row[nc - 1]);
                        }
                        if nc + 1 < w {
                            nm &= !(1u8 << cur_row[nc + 1]);
                        }
                        if let Some(oi) = rp.next_cell_open_idx[nc] {
                            nm &= !next_masks[oi];
                        }
                        if nm == 0 {
                            dead = true;
                            break;
                        }
                    }
                }

                if !dead {
                    let mut key = 0u128;
                    for j in 0..w {
                        key |= (cur_row[j] as u128) << (3 * j);
                    }
                    let base = 3 * w;
                    for oi in 0..rp.n_open_after {
                        key |= (next_masks[oi] as u128) << (base + 5 * oi);
                    }
                    cb(key, &cur_row[..w]);
                }

                // Undo choice at c = w - 1 before trying next value.
                local_masks[lr] &= !bit;
            } else {
                c += 1;
                let lr_next = rp.cell_local_reg[c];
                avail_stack[c] = col_allowed[c] & !bit & !local_masks[lr_next];
            }
        }
    }
}

/// Transpose a board (h x w -> w x h) so wide shallow boards can use the same DP.
fn transpose_board(board: &Board) -> Board {
    let h = board.h;
    let w = board.w;
    let mut reg = vec![0u32; h * w];
    for r in 0..h {
        for c in 0..w {
            reg[c * h + r] = board.region[r * w + c];
        }
    }
    Board::new(w, h, reg)
}

fn transpose_clues(h: usize, w: usize, clues: &[Option<u8>]) -> Vec<Option<u8>> {
    let mut out = vec![None; h * w];
    for r in 0..h {
        for c in 0..w {
            out[c * h + r] = clues[r * w + c];
        }
    }
    out
}

fn transpose_sol(h: usize, w: usize, sol: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; h * w];
    for r in 0..h {
        for c in 0..w {
            out[c * h + r] = sol[r * w + c];
        }
    }
    out
}

/// Exact solution count (capped at `cap`) using frontier DP.
/// Works when `board.w <= 16` or `board.h <= 16`.
pub fn count_solutions(board: &Board, clues: &[Option<u8>], cap: u64) -> (u64, BandStats) {
    if board.w > MAX_DP_WIDTH && board.h <= MAX_DP_WIDTH {
        let tb = transpose_board(board);
        let tc = transpose_clues(board.h, board.w, clues);
        return count_solutions(&tb, &tc, cap);
    }
    let plan = match BandPlan::build(board, clues) {
        Some(p) => p,
        None => return (0, BandStats::default()),
    };

    let mut stats = BandStats {
        layers: plan.h,
        max_states: 0,
        total_states: 0,
        aborted: false,
    };

    let mut cur: FxMap<u128, u64> = FxMap::default();
    plan.for_each_transition(0, 0, |k, _| {
        let e = cur.entry(k).or_insert(0);
        *e = e.saturating_add(1).min(cap);
    });
    stats.max_states = stats.max_states.max(cur.len());
    stats.total_states += cur.len();

    for r in 1..plan.h {
        if cur.is_empty() {
            return (0, stats);
        }
        let mut next: FxMap<u128, u64> = FxMap::default();
        for (&pk, &cnt) in &cur {
            plan.for_each_transition(r, pk, |nk, _| {
                let e = next.entry(nk).or_insert(0);
                *e = e.saturating_add(cnt).min(cap);
            });
        }
        stats.max_states = stats.max_states.max(next.len());
        stats.total_states += next.len();
        cur = next;
    }

    let mut total = 0u64;
    for &cnt in cur.values() {
        total = total.saturating_add(cnt).min(cap);
    }
    (total, stats)
}

/// Exact uniform random witness sampling using forward-reachable + normalized
/// backward DP. If any layer exceeds `max_states_per_layer`, aborts cleanly
/// with `stats.aborted = true` and returns `None`.
pub fn sample_witness_limited(
    board: &Board,
    clues: &[Option<u8>],
    rng: &mut Rng,
    max_states_per_layer: usize,
) -> (Option<Vec<u8>>, BandStats) {
    if board.w > MAX_DP_WIDTH && board.h <= MAX_DP_WIDTH {
        let tb = transpose_board(board);
        let tc = transpose_clues(board.h, board.w, clues);
        let (sol, stats) = sample_witness_limited(&tb, &tc, rng, max_states_per_layer);
        return (sol.map(|s| transpose_sol(tb.h, tb.w, &s)), stats);
    }
    let plan = match BandPlan::build(board, clues) {
        Some(p) => p,
        None => return (None, BandStats::default()),
    };

    let h = plan.h;
    let w = plan.w;
    let mut stats = BandStats {
        layers: h,
        max_states: 0,
        total_states: 0,
        aborted: false,
    };

    // Forward pass: collect reachable states per layer.
    let mut layers: Vec<Vec<u128>> = Vec::with_capacity(h);
    {
        let mut set: FxSet<u128> = FxSet::default();
        plan.for_each_transition(0, 0, |k, _| {
            set.insert(k);
        });
        if set.is_empty() {
            return (None, stats);
        }
        if set.len() > max_states_per_layer {
            stats.max_states = set.len();
            stats.aborted = true;
            return (None, stats);
        }
        stats.max_states = stats.max_states.max(set.len());
        stats.total_states += set.len();
        layers.push(set.into_iter().collect());
    }

    for r in 1..h {
        let mut set: FxSet<u128> = FxSet::default();
        for &pk in &layers[r - 1] {
            plan.for_each_transition(r, pk, |nk, _| {
                set.insert(nk);
            });
            if set.len() > max_states_per_layer {
                stats.max_states = stats.max_states.max(set.len());
                stats.aborted = true;
                return (None, stats);
            }
        }
        if set.is_empty() {
            return (None, stats);
        }
        stats.max_states = stats.max_states.max(set.len());
        stats.total_states += set.len();
        layers.push(set.into_iter().collect());
    }

    // Backward pass: g[r][state] = normalized number of completions from (r, state) to h-1.
    let mut g: Vec<FxMap<u128, f64>> = vec![FxMap::default(); h];
    {
        let mut last = FxMap::default();
        last.reserve(layers[h - 1].len());
        for &k in &layers[h - 1] {
            last.insert(k, 1.0f64);
        }
        g[h - 1] = last;
    }

    for r in (0..h - 1).rev() {
        let mut cur: FxMap<u128, f64> = FxMap::default();
        let next_g = &g[r + 1];
        let mut max_w = 0.0f64;
        for &pk in &layers[r] {
            let mut sum = 0.0f64;
            plan.for_each_transition(r + 1, pk, |nk, _| {
                if let Some(&wgt) = next_g.get(&nk) {
                    sum += wgt;
                }
            });
            if sum > 0.0 {
                if sum > max_w {
                    max_w = sum;
                }
                cur.insert(pk, sum);
            }
        }
        if cur.is_empty() {
            return (None, stats);
        }
        // Normalize layer so max weight == 1.0 (prevents f64 overflow at large h).
        let inv = 1.0 / max_w;
        for v in cur.values_mut() {
            *v = (*v * inv).max(f64::MIN_POSITIVE);
        }
        g[r] = cur;
        // Free forward layer vector we no longer need.
        layers[r + 1].clear();
        layers[r + 1].shrink_to_fit();
    }

    // Forward sampling pass.
    let mut sol = vec![0u8; h * w];
    let mut opts: Vec<(u128, [u8; MAX_DP_WIDTH], f64)> = Vec::new();

    // Row 0
    let mut total_w = 0.0f64;
    plan.for_each_transition(0, 0, |k, row| {
        if let Some(&wgt) = g[0].get(&k) {
            let mut arr = [0u8; MAX_DP_WIDTH];
            arr[..w].copy_from_slice(row);
            total_w += wgt;
            opts.push((k, arr, wgt));
        }
    });
    if opts.is_empty() {
        return (None, stats);
    }
    let mut cur_key = pick_weighted(&opts, total_w, rng, &mut sol[0..w]);

    // Rows 1..h
    for r in 1..h {
        opts.clear();
        total_w = 0.0;
        let next_g = &g[r];
        plan.for_each_transition(r, cur_key, |nk, row| {
            if let Some(&wgt) = next_g.get(&nk) {
                let mut arr = [0u8; MAX_DP_WIDTH];
                arr[..w].copy_from_slice(row);
                total_w += wgt;
                opts.push((nk, arr, wgt));
            }
        });
        if opts.is_empty() {
            return (None, stats);
        }
        cur_key = pick_weighted(&opts, total_w, rng, &mut sol[r * w..(r + 1) * w]);
    }

    debug_assert!(board.is_valid_solution(&sol));
    (Some(sol), stats)
}

/// Run a fast beam forward pass on an unclued board and return `None` if all
/// rows `0..h` have reachable states (SAT), or `Some(r)` for the first row `r`
/// where singleton propagation contradicted or reachable states became empty.
pub fn first_unsat_row(board: &Board, beam_width: usize, rng: &mut Rng) -> Option<usize> {
    let clues = vec![None; board.n()];
    // First run singleton propagation explicitly so if a size-1 cascade contradicts
    // at some row r, we report that exact row r (not row 0!).
    let mut dom = init_domains(board, &clues);
    let mut stack: Vec<u32> = (0..board.n())
        .filter(|&u| dom[u].count_ones() == 1)
        .map(|u| u as u32)
        .collect();
    while let Some(u) = stack.pop() {
        let du = dom[u as usize];
        if du == 0 {
            return Some(u as usize / board.w);
        }
        if du.count_ones() != 1 {
            continue;
        }
        let reg = board.region[u as usize] as usize;
        for &w in &board.region_cells[reg] {
            if w != u && (dom[w as usize] & du) != 0 {
                dom[w as usize] &= !du;
                if dom[w as usize] == 0 {
                    return Some(w as usize / board.w);
                }
                if dom[w as usize].count_ones() == 1 {
                    stack.push(w);
                }
            }
        }
        for &w in &board.neighbors8[u as usize] {
            if (dom[w as usize] & du) != 0 {
                dom[w as usize] &= !du;
                if dom[w as usize] == 0 {
                    return Some(w as usize / board.w);
                }
                if dom[w as usize].count_ones() == 1 {
                    stack.push(w);
                }
            }
        }
    }

    let plan = match BandPlan::build(board, &clues) {
        Some(p) => p,
        None => return Some(0),
    };
    let h = plan.h;
    let beam = beam_width.max(64);
    let raw_cap = beam.saturating_mul(4);

    let cap = |set: FxSet<u128>, rng: &mut Rng| -> Vec<u128> {
        let mut v: Vec<u128> = set.into_iter().collect();
        if v.len() > beam {
            for i in 0..beam {
                let j = i + rng.below(v.len() - i);
                v.swap(i, j);
            }
            v.truncate(beam);
        }
        v
    };

    let mut cur: Vec<u128> = {
        let mut set: FxSet<u128> = FxSet::default();
        plan.for_each_transition(0, 0, |k, _| {
            if set.len() < raw_cap {
                set.insert(k);
            }
        });
        if set.is_empty() {
            return Some(0);
        }
        cap(set, rng)
    };

    for r in 1..h {
        let mut set: FxSet<u128> = FxSet::default();
        let mut order: Vec<usize> = (0..cur.len()).collect();
        rng.shuffle(&mut order);
        for &idx in &order {
            let pk = cur[idx];
            plan.for_each_transition(r, pk, |nk, _| {
                if set.len() < raw_cap {
                    set.insert(nk);
                }
            });
            if set.len() >= raw_cap {
                break;
            }
        }
        if set.is_empty() {
            return Some(r);
        }
        cur = cap(set, rng);
    }
    None
}

/// Convenience wrapper with default generous state cap (2_000_000 states/layer).
pub fn sample_witness(
    board: &Board,
    clues: &[Option<u8>],
    rng: &mut Rng,
) -> (Option<Vec<u8>>, BandStats) {
    sample_witness_limited(board, clues, rng, 2_000_000)
}

/// Witness-anchored beam frontier DP for sampling diverse solutions on boards
/// whose unclued state space is huge (e.g. pentomino-rich 8×n boards).
///
/// Always retains the state along `anchor_sol` (if provided) at every layer,
/// plus up to `beam_width - 1` randomly sampled reachable states per layer,
/// then runs exact normalized backward DP and forward weighted sampling over
/// the retained layered DAG. Guaranteed to succeed whenever `anchor_sol` is valid.
pub fn sample_witness_beam(
    board: &Board,
    clues: &[Option<u8>],
    anchor_sol: Option<&[u8]>,
    beam_width: usize,
    rng: &mut Rng,
) -> (Option<Vec<u8>>, BandStats) {
    if board.w > MAX_DP_WIDTH && board.h <= MAX_DP_WIDTH {
        let tb = transpose_board(board);
        let tc = transpose_clues(board.h, board.w, clues);
        let ta = anchor_sol.map(|s| transpose_sol(board.h, board.w, s));
        let (sol, stats) = sample_witness_beam(&tb, &tc, ta.as_deref(), beam_width, rng);
        return (sol.map(|s| transpose_sol(tb.h, tb.w, &s)), stats);
    }
    let plan = match BandPlan::build(board, clues) {
        Some(p) => p,
        None => return (None, BandStats::default()),
    };

    let h = plan.h;
    let w = plan.w;
    let beam = beam_width.max(1);

    // Precompute the anchor state key at each row r (if an anchor solution was given).
    let anchor_keys: Option<Vec<u128>> = anchor_sol.map(|sol| {
        let mut keys = Vec::with_capacity(h);
        let mut prev_masks = [0u8; MAX_DP_WIDTH];
        for r in 0..h {
            let rp = &plan.rows[r];
            let mut local_masks = [0u8; MAX_DP_WIDTH];
            for lr in 0..rp.n_local {
                if let Some(pi) = rp.local_from_prev[lr] {
                    local_masks[lr] = prev_masks[pi];
                }
            }
            let mut key = 0u128;
            for c in 0..w {
                let v0 = sol[r * w + c] - 1;
                key |= (v0 as u128) << (3 * c);
                local_masks[rp.cell_local_reg[c]] |= 1u8 << v0;
            }
            let mut next_masks = [0u8; MAX_DP_WIDTH];
            let base = 3 * w;
            for oi in 0..rp.n_open_after {
                let m = match rp.open_after_src[oi] {
                    OpenSrc::FromLocal(l) => local_masks[l],
                    OpenSrc::FromPrev(p) => prev_masks[p],
                };
                next_masks[oi] = m;
                key |= (m as u128) << (base + 5 * oi);
            }
            keys.push(key);
            prev_masks = next_masks;
        }
        keys
    });

    let mut stats = BandStats {
        layers: h,
        max_states: 0,
        total_states: 0,
        aborted: false,
    };

    // Helper: cap a set of states to `beam`, always preserving `must_keep`.
    let cap_layer = |set: FxSet<u128>, must_keep: Option<u128>, rng: &mut Rng| -> Vec<u128> {
        let mut v: Vec<u128> = set.into_iter().collect();
        if v.len() > beam {
            // Partial Fisher-Yates for the first `beam` elements.
            for i in 0..beam {
                let j = i + rng.below(v.len() - i);
                v.swap(i, j);
            }
            v.truncate(beam);
            if let Some(ak) = must_keep {
                if !v.contains(&ak) {
                    v[0] = ak;
                }
            }
        }
        v
    };

    // Forward pass with beam capping (also cap raw set insertion at 8*beam to stay O(beam)).
    let raw_cap = beam.saturating_mul(8).max(beam);
    let mut layers: Vec<Vec<u128>> = Vec::with_capacity(h);
    {
        let mut set: FxSet<u128> = FxSet::default();
        plan.for_each_transition(0, 0, |k, _| {
            if set.len() < raw_cap {
                set.insert(k);
            }
        });
        if let Some(ref aks) = anchor_keys {
            set.insert(aks[0]);
        }
        if set.is_empty() {
            return (None, stats);
        }
        let v = cap_layer(set, anchor_keys.as_ref().map(|a| a[0]), rng);
        stats.max_states = stats.max_states.max(v.len());
        stats.total_states += v.len();
        layers.push(v);
    }

    for r in 1..h {
        let mut set: FxSet<u128> = FxSet::default();
        // Shuffle previous layer order so raw_cap doesn't bias toward early keys.
        let mut prev_order: Vec<usize> = (0..layers[r - 1].len()).collect();
        rng.shuffle(&mut prev_order);
        for &idx in &prev_order {
            let pk = layers[r - 1][idx];
            plan.for_each_transition(r, pk, |nk, _| {
                if set.len() < raw_cap {
                    set.insert(nk);
                }
            });
            if set.len() >= raw_cap {
                break;
            }
        }
        if let Some(ref aks) = anchor_keys {
            set.insert(aks[r]);
        }
        if set.is_empty() {
            return (None, stats);
        }
        let v = cap_layer(set, anchor_keys.as_ref().map(|a| a[r]), rng);
        stats.max_states = stats.max_states.max(v.len());
        stats.total_states += v.len();
        layers.push(v);
    }

    // Backward pass over the retained layered DAG.
    let mut g: Vec<FxMap<u128, f64>> = vec![FxMap::default(); h];
    {
        let mut last = FxMap::default();
        last.reserve(layers[h - 1].len());
        for &k in &layers[h - 1] {
            last.insert(k, 1.0f64);
        }
        g[h - 1] = last;
    }

    for r in (0..h - 1).rev() {
        let mut cur: FxMap<u128, f64> = FxMap::default();
        let next_g = &g[r + 1];
        let mut max_w = 0.0f64;
        for &pk in &layers[r] {
            let mut sum = 0.0f64;
            plan.for_each_transition(r + 1, pk, |nk, _| {
                if let Some(&wgt) = next_g.get(&nk) {
                    sum += wgt;
                }
            });
            if sum > 0.0 {
                if sum > max_w {
                    max_w = sum;
                }
                cur.insert(pk, sum);
            }
        }
        if cur.is_empty() {
            return (None, stats);
        }
        let inv = 1.0 / max_w;
        for v in cur.values_mut() {
            *v = (*v * inv).max(f64::MIN_POSITIVE);
        }
        g[r] = cur;
        layers[r + 1].clear();
        layers[r + 1].shrink_to_fit();
    }

    // Forward weighted sampling pass.
    let mut sol = vec![0u8; h * w];
    let mut opts: Vec<(u128, [u8; MAX_DP_WIDTH], f64)> = Vec::new();

    let mut total_w = 0.0f64;
    plan.for_each_transition(0, 0, |k, row| {
        if let Some(&wgt) = g[0].get(&k) {
            let mut arr = [0u8; MAX_DP_WIDTH];
            arr[..w].copy_from_slice(row);
            total_w += wgt;
            opts.push((k, arr, wgt));
        }
    });
    if opts.is_empty() {
        return (None, stats);
    }
    let mut cur_key = pick_weighted(&opts, total_w, rng, &mut sol[0..w]);

    for r in 1..h {
        opts.clear();
        total_w = 0.0;
        let next_g = &g[r];
        plan.for_each_transition(r, cur_key, |nk, row| {
            if let Some(&wgt) = next_g.get(&nk) {
                let mut arr = [0u8; MAX_DP_WIDTH];
                arr[..w].copy_from_slice(row);
                total_w += wgt;
                opts.push((nk, arr, wgt));
            }
        });
        if opts.is_empty() {
            return (None, stats);
        }
        cur_key = pick_weighted(&opts, total_w, rng, &mut sol[r * w..(r + 1) * w]);
    }

    debug_assert!(board.is_valid_solution(&sol));
    (Some(sol), stats)
}

fn pick_weighted(
    opts: &[(u128, [u8; MAX_DP_WIDTH], f64)],
    total_w: f64,
    rng: &mut Rng,
    out_row: &mut [u8],
) -> u128 {
    // Uniform float in [0, 1) from 53 random bits.
    let u = ((rng.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
    let mut target = u * total_w;
    let mut chosen = opts.len() - 1;
    for (i, &(_, _, wgt)) in opts.iter().enumerate() {
        if target < wgt {
            chosen = i;
            break;
        }
        target -= wgt;
    }
    let (key, ref row, _) = opts[chosen];
    for c in 0..out_row.len() {
        out_row[c] = row[c] + 1; // convert 0..5 back to 1..=5
    }
    key
}
