//! Exact backtracking solver with forward checking + MRV.
//! Used for witness construction (first solution) and uniqueness verification
//! (count solutions up to a limit).

use super::model::{init_domains, propagate, Board};

pub struct SolveResult {
    /// Number of solutions found (capped at `limit`).
    pub count: usize,
    /// First solution found, if any.
    pub first: Option<Vec<u8>>,
}

/// Solve the board under the given clues, counting up to `limit` solutions.
pub fn solve(board: &Board, clues: &[Option<u8>], limit: usize) -> SolveResult {
    let n = board.n();
    let mut domains = init_domains(board, clues);
    let mut stack: Vec<u32> = (0..n)
        .filter(|&u| domains[u].count_ones() == 1)
        .map(|u| u as u32)
        .collect();
    if !propagate(board, &mut domains, &mut stack) {
        return SolveResult {
            count: 0,
            first: None,
        };
    }
    let mut count = 0usize;
    let mut first = None;
    bt(board, &mut domains, limit, &mut count, &mut first);
    SolveResult { count, first }
}

/// Find any valid complete solution (no clues). Convenience wrapper.
pub fn solve_first(board: &Board) -> Option<Vec<u8>> {
    solve(board, &vec![None; board.n()], 1).first
}

/// Randomized variant: MRV with random tie-breaking and shuffled value order,
/// producing a "fresh" random valid assignment rather than the first one.
pub fn solve_first_random(board: &Board, rng: &mut super::rng::Rng) -> Option<Vec<u8>> {
    solve_random_with_clues(board, &vec![None; board.n()], rng)
}

/// Randomized greedy with restarts: assign cells in a random order, each
/// taking a random still-legal value (legal = within region size, distinct
/// from assigned King's neighbors and region-mates). On deadlock, restart.
/// Fast and produces random-looking assignments; good for small/medium boards.
pub fn solve_random_greedy(
    board: &Board,
    rng: &mut super::rng::Rng,
    max_restarts: usize,
) -> Option<Vec<u8>> {
    let n = board.n();
    for _ in 0..max_restarts {
        let mut order: Vec<u32> = (0..n as u32).collect();
        rng.shuffle(&mut order);
        let mut sol = vec![0u8; n];
        let mut ok = true;
        for &u in &order {
            let uu = u as usize;
            let s = board.region_size[board.region[uu] as usize] as u8;
            let reg = board.region[uu] as usize;
            let mut allowed: Vec<u8> = Vec::new();
            for v in 1..=s {
                let mut free = true;
                for &w in &board.neighbors8[uu] {
                    if sol[w as usize] == v {
                        free = false;
                        break;
                    }
                }
                if free {
                    for &w in &board.region_cells[reg] {
                        if w != u && sol[w as usize] == v {
                            free = false;
                            break;
                        }
                    }
                }
                if free {
                    allowed.push(v);
                }
            }
            if allowed.is_empty() {
                ok = false;
                break;
            }
            sol[uu] = allowed[rng.below(allowed.len())];
        }
        if ok {
            debug_assert!(board.is_valid_solution(&sol));
            return Some(sol);
        }
    }
    None
}

/// Randomized solve under given clues (clued cells are pinned).
pub fn solve_random_with_clues(
    board: &Board,
    clues: &[Option<u8>],
    rng: &mut super::rng::Rng,
) -> Option<Vec<u8>> {
    let n = board.n();
    let mut domains = init_domains(board, clues);
    let mut stack: Vec<u32> = (0..n)
        .filter(|&u| domains[u].count_ones() == 1)
        .map(|u| u as u32)
        .collect();
    if !propagate(board, &mut domains, &mut stack) {
        return None;
    }
    let mut found = None;
    bt_random(board, &mut domains, rng, &mut found);
    found
}

fn bt_random(
    board: &Board,
    domains: &mut Vec<u8>,
    rng: &mut super::rng::Rng,
    found: &mut Option<Vec<u8>>,
) {
    if found.is_some() {
        return;
    }
    // MRV with random tie-break among the smallest domains.
    let mut best_sz = u32::MAX;
    for u in 0..board.n() {
        let c = domains[u].count_ones();
        if c > 1 && c < best_sz {
            best_sz = c;
        }
    }
    if best_sz == u32::MAX {
        *found = Some(
            domains
                .iter()
                .map(|d| d.trailing_zeros() as u8 + 1)
                .collect(),
        );
        return;
    }
    let cands: Vec<usize> = (0..board.n())
        .filter(|&u| domains[u].count_ones() == best_sz)
        .collect();
    let u = cands[rng.below(cands.len())];
    let mut vals: Vec<u8> = (0..8u8).filter(|d| domains[u] & (1 << d) != 0).collect();
    rng.shuffle(&mut vals);
    for d in vals {
        let bit = 1u8 << d;
        let mut nd = domains.clone();
        nd[u] = bit;
        let mut stack = vec![u as u32];
        if propagate(board, &mut nd, &mut stack) {
            bt_random(board, &mut nd, rng, found);
            if found.is_some() {
                return;
            }
        }
    }
}

/// Localized uniqueness check: does there exist a valid completion of `clues`
/// that differs from `witness` on at least one cell of `core_cells`?
/// Returns such an alternative (restricted to the board) if found.
/// Sound direction: if this returns None, no global solution differs from
/// `witness` on any core cell.
pub fn has_alternative(
    board: &Board,
    clues: &[Option<u8>],
    witness: &[u8],
    core_cells: &[u32],
) -> Option<Vec<u8>> {
    let n = board.n();
    let mut domains = init_domains(board, clues);
    let mut stack: Vec<u32> = (0..n)
        .filter(|&u| domains[u].count_ones() == 1)
        .map(|u| u as u32)
        .collect();
    if !propagate(board, &mut domains, &mut stack) {
        return None;
    }
    let mut found = None;
    bt_nogood(board, &mut domains, witness, core_cells, &mut found);
    found
}

fn bt_nogood(
    board: &Board,
    domains: &mut Vec<u8>,
    witness: &[u8],
    core_cells: &[u32],
    found: &mut Option<Vec<u8>>,
) {
    if found.is_some() {
        return;
    }
    let mut best: Option<usize> = None;
    let mut best_sz = u32::MAX;
    for u in 0..board.n() {
        let c = domains[u].count_ones();
        if c > 1 && c < best_sz {
            best_sz = c;
            best = Some(u);
            if c == 2 {
                break;
            }
        }
    }
    match best {
        None => {
            let sol: Vec<u8> = domains
                .iter()
                .map(|d| d.trailing_zeros() as u8 + 1)
                .collect();
            // Count only solutions differing from the witness on the core.
            if core_cells.iter().any(|&u| sol[u as usize] != witness[u as usize]) {
                *found = Some(sol);
            }
        }
        Some(u) => {
            let du = domains[u];
            for d in 0..8u8 {
                let bit = 1u8 << d;
                if du & bit == 0 {
                    continue;
                }
                let mut nd = domains.clone();
                nd[u] = bit;
                let mut stack = vec![u as u32];
                if propagate(board, &mut nd, &mut stack) {
                    bt_nogood(board, &mut nd, witness, core_cells, found);
                    if found.is_some() {
                        return;
                    }
                }
            }
        }
    }
}

fn bt(
    board: &Board,
    domains: &mut Vec<u8>,
    limit: usize,
    count: &mut usize,
    first: &mut Option<Vec<u8>>,
) {
    if *count >= limit {
        return;
    }
    // MRV: pick the unassigned cell with the smallest domain.
    let mut best: Option<usize> = None;
    let mut best_sz = u32::MAX;
    for u in 0..board.n() {
        let c = domains[u].count_ones();
        if c > 1 && c < best_sz {
            best_sz = c;
            best = Some(u);
            if c == 2 {
                break;
            }
        }
    }
    match best {
        None => {
            // Every domain is a singleton (propagation guarantees non-empty).
            *count += 1;
            if first.is_none() {
                *first = Some(
                    domains
                        .iter()
                        .map(|d| d.trailing_zeros() as u8 + 1)
                        .collect(),
                );
            }
        }
        Some(u) => {
            let du = domains[u];
            for d in 0..8u8 {
                let bit = 1u8 << d;
                if du & bit == 0 {
                    continue;
                }
                let mut nd = domains.clone();
                nd[u] = bit;
                let mut stack = vec![u as u32];
                if propagate(board, &mut nd, &mut stack) {
                    bt(board, &mut nd, limit, count, first);
                    if *count >= limit {
                        return;
                    }
                }
            }
        }
    }
}

/// Budgeted randomized backtracking with restarts: each attempt is capped at
/// `budget` search nodes, so thrashing is bounded; across restarts we get a
/// random-looking valid assignment. Works well for small boards (<=~20x20).
pub fn solve_random_budgeted(
    board: &Board,
    rng: &mut super::rng::Rng,
    budget: usize,
    restarts: usize,
) -> Option<Vec<u8>> {
    let n = board.n();
    for _ in 0..restarts {
        let mut domains = init_domains(board, &vec![None; n]);
        let mut stack: Vec<u32> = (0..n)
            .filter(|&u| domains[u].count_ones() == 1)
            .map(|u| u as u32)
            .collect();
        if !propagate(board, &mut domains, &mut stack) {
            continue;
        }
        let mut nodes = 0usize;
        let mut found = None;
        bt_budgeted(board, &mut domains, rng, &mut nodes, budget, &mut found);
        if let Some(s) = found {
            return Some(s);
        }
    }
    None
}

fn bt_budgeted(
    board: &Board,
    domains: &mut Vec<u8>,
    rng: &mut super::rng::Rng,
    nodes: &mut usize,
    budget: usize,
    found: &mut Option<Vec<u8>>,
) {
    if found.is_some() || *nodes >= budget {
        return;
    }
    *nodes += 1;
    let mut best_sz = u32::MAX;
    for u in 0..board.n() {
        let c = domains[u].count_ones();
        if c > 1 && c < best_sz {
            best_sz = c;
        }
    }
    if best_sz == u32::MAX {
        *found = Some(domains.iter().map(|d| d.trailing_zeros() as u8 + 1).collect());
        return;
    }
    let cands: Vec<usize> = (0..board.n())
        .filter(|&u| domains[u].count_ones() == best_sz)
        .collect();
    let u = cands[rng.below(cands.len())];
    let mut vals: Vec<u8> = (0..8u8).filter(|d| domains[u] & (1 << d) != 0).collect();
    rng.shuffle(&mut vals);
    for d in vals {
        let bit = 1u8 << d;
        let mut nd = domains.clone();
        nd[u] = bit;
        let mut st = vec![u as u32];
        if propagate(board, &mut nd, &mut st) {
            bt_budgeted(board, &mut nd, rng, nodes, budget, found);
            if found.is_some() {
                return;
            }
        }
    }
}
