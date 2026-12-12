//! Phase 1: seam-aware polyomino partitioning (single-board version).
//!
//! Grows compact regions via randomized breadth-first expansion from random
//! seed cells, preferring frontier cells that keep the polyomino compact.

use super::model::{Board, MAX_REGION};
use super::rng::Rng;

/// Target-size distribution (percent) for sizes 1..=5, per the plan:
/// ~5% size 1-2, 25% size 3, 40% size 4, 30% size 5.
const SIZE_WEIGHTS: [u32; 5] = [2, 3, 25, 40, 30];

fn sample_target_size(rng: &mut Rng, max_size: u32) -> u32 {
    let m = max_size.min(MAX_REGION) as usize;
    let total: u32 = SIZE_WEIGHTS[..m].iter().sum();
    let mut x = rng.below(total as usize) as u32;
    for (i, &w) in SIZE_WEIGHTS[..m].iter().enumerate() {
        if x < w {
            return (i + 1) as u32;
        }
        x -= w;
    }
    m as u32
}

/// Partition the h x w grid into 4-connected regions of size 1..=max_size.
pub fn partition(h: usize, w: usize, rng: &mut Rng, max_size: u32) -> Board {
    let n = h * w;
    let mut region = vec![u32::MAX; n];
    let mut next_region: u32 = 0;

    while region.iter().any(|&r| r == u32::MAX) {
        // Pick a random unassigned seed.
        let seed = loop {
            let u = rng.below(n);
            if region[u] == u32::MAX {
                break u;
            }
        };
        let target = sample_target_size(rng, max_size) as usize;
        let rid = next_region;
        next_region += 1;

        region[seed] = rid;
        let mut cells = vec![seed];

        while cells.len() < target {
            // Frontier: unassigned cells 4-adjacent to the region.
            let mut best: Option<usize> = None;
            let mut best_score = i32::MIN;
            for &u in &cells {
                let (r, c) = (u / w, u % w);
                for (dr, dc) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let rr = r as isize + dr;
                    let cc = c as isize + dc;
                    if rr < 0 || rr >= h as isize || cc < 0 || cc >= w as isize {
                        continue;
                    }
                    let v = rr as usize * w + cc as usize;
                    if region[v] != u32::MAX {
                        continue;
                    }
                    // Compactness score: reward adjacency to the region.
                    let (vr, vc) = (v / w, v % w);
                    let mut orth = 0i32;
                    let mut diag = 0i32;
                    for dr2 in -1isize..=1 {
                        for dc2 in -1isize..=1 {
                            if dr2 == 0 && dc2 == 0 {
                                continue;
                            }
                            let rr2 = vr as isize + dr2;
                            let cc2 = vc as isize + dc2;
                            if rr2 < 0 || rr2 >= h as isize || cc2 < 0 || cc2 >= w as isize {
                                continue;
                            }
                            let w2 = rr2 as usize * w + cc2 as usize;
                            if region[w2] == rid {
                                if dr2.abs() + dc2.abs() == 1 {
                                    orth += 1;
                                } else {
                                    diag += 1;
                                }
                            }
                        }
                    }
                    let score = 3 * orth + diag + rng.below(2) as i32;
                    if score > best_score {
                        best_score = score;
                        best = Some(v);
                    }
                }
            }
            match best {
                Some(v) => {
                    region[v] = rid;
                    cells.push(v);
                }
                None => break, // region boxed in; finalize at current size
            }
        }
    }

    Board::new(h, w, region)
}
