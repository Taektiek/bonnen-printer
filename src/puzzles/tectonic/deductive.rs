//! Human-style deductive solver (Tiers 1-4, optionally Tier 5 later).
//!
//! All rules are sound: every elimination holds in every valid completion
//! consistent with the clues. If the solver reduces every cell to a singleton,
//! the puzzle has a unique solution by construction.

use super::model::{init_domains, propagate, Board};

#[derive(Clone)]
pub struct DeductiveStats {
    /// All cells reduced to a singleton.
    pub solved: bool,
    /// A contradiction was derived (clues inconsistent) - should not happen
    /// with clues taken from a valid witness.
    pub contradiction: bool,
    /// Number of rule applications per tier (index = tier number, 1..=4).
    pub tier_counts: [u32; 5],
    /// Highest tier that fired at least once (0 if only propagation/singles).
    pub max_tier: u8,
    /// Final domains.
    pub domains: Vec<u8>,
}

impl DeductiveStats {
    pub fn value_of(&self, u: u32) -> Option<u8> {
        let d = self.domains[u as usize];
        if d.count_ones() == 1 {
            Some(d.trailing_zeros() as u8 + 1)
        } else {
            None
        }
    }
}

/// Run the deductive solver. `max_tier` caps which rule tiers are allowed.
pub fn deductive_solve(board: &Board, clues: &[Option<u8>], max_tier: u8) -> DeductiveStats {
    let n = board.n();
    let mut domains = init_domains(board, clues);
    let mut tier_counts = [0u32; 5];
    let mut max_tier_seen = 0u8;
    let mut stack: Vec<u32> = (0..n)
        .filter(|&u| domains[u].count_ones() == 1)
        .map(|u| u as u32)
        .collect();
    if !propagate(board, &mut domains, &mut stack) {
        return DeductiveStats {
            solved: false,
            contradiction: true,
            tier_counts,
            max_tier: max_tier_seen,
            domains,
        };
    }

    let mut progress = true;
    while progress {
        progress = false;

        // ---- Rule 2: hidden single in region ----
        if max_tier >= 2 {
            for reg in 0..board.region_cells.len() {
                let cells = &board.region_cells[reg];
                let size = board.region_size[reg];
                // A region cut by a window boundary may legitimately have its
                // holder of value d outside the window: hidden singles and
                // missing-holder contradictions are ONLY sound on complete regions.
                if cells.len() as u32 != size {
                    continue;
                }
                for d in 1..=size as u8 {
                    let bit = 1u8 << (d - 1);
                    let mut holder: Option<u32> = None;
                    let mut cnt = 0u32;
                    for &u in cells {
                        if domains[u as usize] & bit != 0 {
                            cnt += 1;
                            holder = Some(u);
                        }
                    }
                    if cnt == 0 {
                        return DeductiveStats {
                            solved: false,
                            contradiction: true,
                            tier_counts,
                            max_tier: max_tier_seen,
                            domains,
                        };
                    }
                    if cnt == 1 {
                        let u = holder.unwrap() as usize;
                        if domains[u].count_ones() > 1 {
                            domains[u] = bit;
                            tier_counts[2] += 1;
                            max_tier_seen = max_tier_seen.max(2);
                            stack.push(u as u32);
                            progress = true;
                        }
                    }
                }
            }
        }

        // ---- Rule 3: King's adjacency exclusion (pointing) ----
        if max_tier >= 3 {
            for reg in 0..board.region_cells.len() {
                let cells = &board.region_cells[reg];
                let size = board.region_size[reg];
                // Pointing is only sound when ALL cells of the region are inside
                // the (sub-)board; otherwise `d` could live in an out-of-window cell.
                if cells.len() as u32 != size {
                    continue;
                }
                for d in 1..=size as u8 {
                    let bit = 1u8 << (d - 1);
                    let holders: Vec<u32> = cells
                        .iter()
                        .copied()
                        .filter(|&u| domains[u as usize] & bit != 0)
                        .collect();
                    if holders.is_empty() {
                        return DeductiveStats {
                            solved: false,
                            contradiction: true,
                            tier_counts,
                            max_tier: max_tier_seen,
                            domains,
                        };
                    }
                    // Common King's neighbors of all holders, outside this region.
                    let mut common: Option<Vec<u32>> = None;
                    for &u in &holders {
                        let nb: Vec<u32> = board.neighbors8[u as usize].clone();
                        common = Some(match common {
                            None => nb,
                            Some(c) => c.into_iter().filter(|w| nb.contains(w)).collect(),
                        });
                    }
                    if let Some(c) = common {
                        for w in c {
                            if board.region[w as usize] as usize == reg {
                                continue;
                            }
                            if domains[w as usize] & bit != 0 {
                                domains[w as usize] &= !bit;
                                tier_counts[3] += 1;
                                max_tier_seen = max_tier_seen.max(3);
                                progress = true;
                                if domains[w as usize] == 0 {
                                    return DeductiveStats {
                                        solved: false,
                                        contradiction: true,
                                        tier_counts,
                                        max_tier: max_tier_seen,
                                        domains,
                                    };
                                }
                                if domains[w as usize].count_ones() == 1 {
                                    stack.push(w);
                                }
                            }
                        }
                    }
                }
            }
        }

        // ---- Rule 4: subset / pigeonhole lock within a region ----
        if max_tier >= 4 {
            for reg in 0..board.region_cells.len() {
                let cells = &board.region_cells[reg];
                let size = board.region_size[reg] as usize;
                if size < 3 {
                    continue;
                }
                // Naked subsets of size k = 2..size-1 within the region.
                for k in 2..size {
                    let mut combo: Vec<u32> = Vec::with_capacity(k);
                    if naked_subset(board, &mut domains, reg, cells, k, &mut combo, 0, &mut tier_counts, &mut max_tier_seen, &mut stack)
                    {
                        progress = true;
                    }
                }
            }
        }

        if progress {
            if !propagate(board, &mut domains, &mut stack) {
                return DeductiveStats {
                    solved: false,
                    contradiction: true,
                    tier_counts,
                    max_tier: max_tier_seen,
                    domains,
                };
            }
        }
    }

    let solved = domains.iter().all(|d| d.count_ones() == 1);
    DeductiveStats {
        solved,
        contradiction: false,
        tier_counts,
        max_tier: max_tier_seen,
        domains,
    }
}

/// Recursive enumeration of k-combinations of `cells`; when a combination's
/// domain union has exactly k values, eliminate those values from the other
/// cells of the region and from all common King's neighbors outside it.
#[allow(clippy::too_many_arguments)]
fn naked_subset(
    board: &Board,
    domains: &mut Vec<u8>,
    reg: usize,
    cells: &[u32],
    k: usize,
    combo: &mut Vec<u32>,
    start: usize,
    tier_counts: &mut [u32; 5],
    max_tier_seen: &mut u8,
    stack: &mut Vec<u32>,
) -> bool {
    if combo.len() == k {
        let mut union = 0u8;
        for &u in combo.iter() {
            union |= domains[u as usize];
        }
        if union.count_ones() as usize != k {
            return false;
        }
        let mut changed = false;
        // Eliminate union from other cells in the region.
        for &u in cells {
            if combo.contains(&u) {
                continue;
            }
            let du = domains[u as usize];
            let nd = du & !union;
            if nd != du {
                domains[u as usize] = nd;
                changed = true;
                if nd.count_ones() == 1 {
                    stack.push(u);
                }
            }
        }
        // Eliminate union from common King's neighbors outside the region:
        // if w took any value of the union, it would clash with one of the
        // k cells (they collectively occupy all k union values).
        let mut common: Option<Vec<u32>> = None;
        for &u in combo.iter() {
            let nb = &board.neighbors8[u as usize];
            common = Some(match common.take() {
                None => nb.clone(),
                Some(c) => c.into_iter().filter(|w| nb.contains(w)).collect(),
            });
        }
        if let Some(c) = common {
            for w in c {
                if board.region[w as usize] as usize == reg {
                    continue;
                }
                let dw = domains[w as usize];
                let nd = dw & !union;
                if nd != dw {
                    domains[w as usize] = nd;
                    changed = true;
                    if nd.count_ones() == 1 {
                        stack.push(w);
                    }
                }
            }
        }
        if changed {
            tier_counts[4] += 1;
            *max_tier_seen = (*max_tier_seen).max(4);
        }
        return changed;
    }
    for i in start..cells.len() {
        combo.push(cells[i]);
        let r = naked_subset(board, domains, reg, cells, k, combo, i + 1, tier_counts, max_tier_seen, stack);
        combo.pop();
        if r {
            // Note: continuing enumeration after a change is still sound;
            // domains only shrink, so previously-true facts remain true.
        }
    }
    false
}
