//! Randomized CP solver for witness re-rolling at scale.
//!
//! Stronger propagation than plain forward checking: AC-3 over King's
//! inequality edges plus region all-diff (pigeonhole + hidden-single) with a
//! work queue. Search: MRV with random tie-break, shuffled value order,
//! backtracking, and Luby restarts so randomization can't thrash forever.

use super::model::Board;
use super::rng::Rng;

/// Peers of a cell for propagation: king-neighbors + region-mates.
fn peers(board: &Board, u: usize, out: &mut Vec<u32>) {
    out.clear();
    out.extend_from_slice(&board.neighbors8[u]);
    let reg = board.region[u] as usize;
    out.extend(board.region_cells[reg].iter().copied());
}

/// AC-3 style propagation. Returns false on contradiction.
fn propagate(board: &Board, domains: &mut [u8], queue: &mut Vec<u32>) -> bool {
    let n = board.n();
    let mut inq = vec![false; n];
    for &u in queue.iter() {
        inq[u as usize] = true;
    }
    let mut peers_buf = Vec::with_capacity(16);
    while let Some(u) = queue.pop() {
        let uu = u as usize;
        inq[uu] = false;
        let du = domains[uu];
        if du == 0 {
            return false;
        }
        peers(board, uu, &mut peers_buf);
        for &w in &peers_buf {
            if w == u {
                continue;
            }
            let dw = domains[w as usize];
            // Revise w against u: if D(u) is the singleton {x}, remove x from D(w).
            if dw & !du == 0 && dw != 0 {
                // every value of w is in du... only singleton-du matters:
            }
            if du.count_ones() == 1 && dw & du != 0 {
                domains[w as usize] = dw & !du;
                if domains[w as usize] == 0 {
                    return false;
                }
                if !inq[w as usize] {
                    queue.push(w);
                    inq[w as usize] = true;
                }
            }
        }
        // Region all-diff: pigeonhole + hidden single. Only sound when the
        // region is complete inside this board (cut window regions must be
        // skipped: a value may belong to an out-of-window region cell).
        let reg = board.region[uu] as usize;
        let cells = &board.region_cells[reg];
        if cells.len() > 1 && cells.len() == board.region_size[reg] as usize {
            let mut union = 0u8;
            let mut counts = [0u8; 8];
            for &c in cells {
                let dc = domains[c as usize];
                union |= dc;
                for d in 0..8u8 {
                    if dc & (1 << d) != 0 {
                        counts[d as usize] += 1;
                    }
                }
            }
            if union.count_ones() < cells.len() as u32 {
                return false; // pigeonhole: not enough values for all cells
            }
            // Hidden single: value d possible in exactly one cell -> assign.
            for d in 0..8u8 {
                if counts[d as usize] == 1 {
                    // find the cell
                    for &c in cells {
                        if domains[c as usize] & (1 << d) != 0 {
                            if domains[c as usize].count_ones() != 1 {
                                domains[c as usize] = 1 << d;
                                if !inq[c as usize] {
                                    queue.push(c);
                                    inq[c as usize] = true;
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
    }
    true
}

fn luby(i: usize) -> usize {
    luby_gen(i)
}

fn luby_gen(i: usize) -> usize {
    // Luby et al. sequence: u_1=1; u_{2^k-1}=2^{k-1}; recursive.
    fn u(n: usize) -> usize {
        let mut k = 1;
        while (1usize << k) - 1 < n {
            k += 1;
        }
        if n == (1usize << k) - 1 {
            1 << (k - 1)
        } else {
            u(n - (1 << (k - 1)) + 1)
        }
    }
    u(i + 1)
}

/// Solve with randomized search + Luby restarts. Returns a random valid
/// completion of `clues` (clues pinned), or None.
pub fn solve_cp_random(board: &Board, clues: &[Option<u8>], rng: &mut Rng, max_restarts: usize) -> Option<Vec<u8>> {
    let n = board.n();
    for restart in 0..max_restarts {
        let budget = luby(restart + 1) * 2000;
        let mut domains: Vec<u8> = (0..n)
            .map(|u| match clues[u] {
                Some(v) => 1u8 << (v - 1),
                None => board.full_domain(u as u32),
            })
            .collect();
        let mut queue: Vec<u32> = (0..n)
            .filter(|&u| domains[u].count_ones() == 1)
            .map(|u| u as u32)
            .collect();
        if !propagate(board, &mut domains, &mut queue) {
            continue;
        }
        let mut found = None;
        let mut nodes = 0usize;
        bt(board, &mut domains, rng, &mut nodes, budget, &mut found);
        if let Some(s) = found {
            return Some(s);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn bt(
    board: &Board,
    domains: &mut Vec<u8>,
    rng: &mut Rng,
    nodes: &mut usize,
    budget: usize,
    found: &mut Option<Vec<u8>>,
) {
    if found.is_some() || *nodes >= budget {
        return;
    }
    *nodes += 1;
    // MRV with random tie-break.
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
        let mut queue = vec![u as u32];
        if propagate(board, &mut nd, &mut queue) {
            bt(board, &mut nd, rng, nodes, budget, found);
            if found.is_some() {
                return;
            }
        }
    }
}
