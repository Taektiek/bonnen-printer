//! Layout reshape: local-search pass that turns the periodic 2x2-block base
//! into organic, interlocking polyominoes while keeping a valid witness.
//!
//! Moves: (a) move a boundary cell into an adjacent region (sizes stay in
//! 1..=5, both regions stay 4-connected), (b) swap two boundary cells
//! between regions. After each structural move, the values of the (at most
//! two) affected regions are re-solved by a tiny backtracking search that
//! respects the fixed values outside them. Every accepted move keeps the
//! global witness valid, so no global re-solve or seam repair is needed.

use super::rng::Rng;

fn neighbors8(h: usize, w: usize) -> Vec<Vec<u32>> {
    let mut nb = vec![Vec::with_capacity(8); h * w];
    for r in 0..h {
        for c in 0..w {
            let u = r * w + c;
            for dr in -1i32..=1 {
                for dc in -1i32..=1 {
                    if dr == 0 && dc == 0 {
                        continue;
                    }
                    let rr = r as i32 + dr;
                    let cc = c as i32 + dc;
                    if rr >= 0 && rr < h as i32 && cc >= 0 && cc < w as i32 {
                        nb[u].push((rr as usize * w + cc as usize) as u32);
                    }
                }
            }
        }
    }
    nb
}

fn orth_neighbors(h: usize, w: usize, u: u32) -> Vec<u32> {
    let (r, c) = (u as usize / w, u as usize % w);
    let mut out = Vec::with_capacity(4);
    for (dr, dc) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
        let rr = r as i32 + dr;
        let cc = c as i32 + dc;
        if rr >= 0 && rr < h as i32 && cc >= 0 && cc < w as i32 {
            out.push((rr as usize * w + cc as usize) as u32);
        }
    }
    out
}

/// Is the subgraph induced by `cells` (all of region `a`) 4-connected?
fn connected(h: usize, w: usize, cells: &[u32]) -> bool {
    if cells.len() <= 1 {
        return true;
    }
    let wanted: Vec<u32> = cells.to_vec();
    let mut seen = vec![false; h * w];
    let mut stack = vec![wanted[0]];
    seen[wanted[0] as usize] = true;
    let mut count = 0usize;
    while let Some(u) = stack.pop() {
        count += 1;
        for v in orth_neighbors(h, w, u) {
            if !seen[v as usize] && wanted.contains(&v) {
                seen[v as usize] = true;
                stack.push(v);
            }
        }
    }
    count == wanted.len()
}

/// Re-solve the values of the cells in `affected` given the fixed `value` of
/// all other cells. `region_cells` must list the cells of every region.
/// Returns a full value vector or None.
/// Public wrapper so other modules can re-solve arbitrary cell sets.
pub fn local_resolve_pub(
    h: usize,
    w: usize,
    n8: &[Vec<u32>],
    region: &[u32],
    region_cells: &[Vec<u32>],
    value: &[u8],
    affected: &[u32],
    rng: &mut Rng,
) -> Option<Vec<(u32, u8)>> {
    local_resolve(h, w, n8, region, region_cells, value, affected, rng)
}

fn local_resolve(
    h: usize,
    w: usize,
    n8: &[Vec<u32>],
    region: &[u32],
    region_cells: &[Vec<u32>],
    value: &[u8],
    affected: &[u32],
    rng: &mut Rng,
) -> Option<Vec<(u32, u8)>> {
    let _ = (h, w);
    let in_aff: std::collections::HashSet<u32> = affected.iter().copied().collect();
    let aff_idx: std::collections::HashMap<u32, usize> =
        affected.iter().enumerate().map(|(i, &u)| (u, i)).collect();
    // TRUE region size per affected region (affected may cut a region).
    let mut domains: Vec<u8> = Vec::with_capacity(affected.len());
    for &u in affected {
        let r = region[u as usize] as usize;
        let s = region_cells[r].len() as u8;
        let mut mask = 0u8;
        for d in 0..s {
            mask |= 1 << d;
        }
        // Exclude values of fixed cells: king-neighbors AND same-region cells
        // (same-region cells need not be king-adjacent, e.g. L-shape ends).
        for &x in &n8[u as usize] {
            if !in_aff.contains(&x) {
                mask &= !(1 << (value[x as usize] - 1));
            }
        }
        for &x in &region_cells[r] {
            if !in_aff.contains(&x) {
                mask &= !(1 << (value[x as usize] - 1));
            }
        }
        if mask == 0 {
            return None;
        }
        domains.push(mask);
    }

    let mut assign = vec![0u8; affected.len()];

    fn bt(
        n8: &[Vec<u32>],
        region: &[u32],
        region_cells: &[Vec<u32>],
        in_aff: &std::collections::HashSet<u32>,
        aff_idx: &std::collections::HashMap<u32, usize>,
        affected: &[u32],
        domains: &[u8],
        assign: &mut [u8],
        value: &[u8],
        rng: &mut Rng,
        depth: usize,
    ) -> bool {
        if depth == affected.len() {
            return true;
        }
        // MRV pick.
        let mut best = None;
        let mut best_cnt = u32::MAX;
        for i in 0..affected.len() {
            if assign[i] != 0 {
                continue;
            }
            let c = domains[i].count_ones();
            if c < best_cnt {
                best_cnt = c;
                best = Some(i);
            }
        }
        let i = best.unwrap();
        let u = affected[i] as usize;
        // Randomized value order for variety.
        let mut vals: Vec<u8> = (0..8u8).filter(|d| domains[i] & (1 << d) != 0).collect();
        rng.shuffle(&mut vals);
        for d in vals {
            let v = d + 1;
            let mut ok = true;
            // King's non-equality: assigned affected cells + fixed cells.
            for &x in &n8[u] {
                if let Some(&j) = aff_idx.get(&x) {
                    if assign[j] == v {
                        ok = false;
                        break;
                    }
                } else if value[x as usize] == v {
                    ok = false;
                    break;
                }
            }
            // Same-region all-different: assigned affected + fixed same-region.
            if ok {
                for (j, &a) in affected.iter().enumerate() {
                    if assign[j] != 0 && region[a as usize] == region[u] && assign[j] == v {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                for &x in &region_cells[region[u] as usize] {
                    if !in_aff.contains(&x) && value[x as usize] == v {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                continue;
            }
            assign[i] = v;
            if bt(n8, region, region_cells, in_aff, aff_idx, affected, domains, assign, value, rng, depth + 1) {
                return true;
            }
            assign[i] = 0;
        }
        false
    }

    if bt(n8, region, region_cells, &in_aff, &aff_idx, affected, &domains, &mut assign, value, rng, 0) {
        Some(
            affected
                .iter()
                .enumerate()
                .map(|(i, &u)| (u, assign[i]))
                .collect(),
        )
    } else {
        None
    }
}

/// Value re-solve: repeatedly pick a random region and re-solve its values
/// from scratch with randomized backtracking (cells outside the region are
/// fixed). Always succeeds (the current assignment is a witness), and the
/// randomization picks a different valid permutation, breaking value-level
/// periodicity left by the constructive base. Cheap: regions have <= 5 cells.
pub fn value_shuffle(
    h: usize,
    w: usize,
    region: &[u32],
    value: &mut Vec<u8>,
    rng: &mut Rng,
    iterations: usize,
) {
    let n8 = neighbors8(h, w);
    let nregions = region.iter().max().map(|m| *m as usize + 1).unwrap_or(0);
    let mut region_cells: Vec<Vec<u32>> = vec![Vec::new(); nregions];
    for (u, &r) in region.iter().enumerate() {
        region_cells[r as usize].push(u as u32);
    }
    let _ = h;
    for _ in 0..iterations {
        let r = rng.below(nregions);
        let affected = region_cells[r].clone();
        if let Some(nv) = local_resolve(h, w, &n8, region, &region_cells, value, &affected, rng) {
            for (u, v) in nv {
                value[u as usize] = v;
            }
        }
    }
}

/// Window reshuffle: pick a random (2R+1)^2 window and re-solve ALL its cells
/// from scratch with randomized backtracking, keeping cells outside fixed.
/// Much stronger than single-region permutations at breaking local value
/// periodicity, because whole neighborhoods change coherently.
pub fn window_reshuffle(
    h: usize,
    w: usize,
    region: &[u32],
    value: &mut Vec<u8>,
    rng: &mut Rng,
    iterations: usize,
    radius: usize,
) {
    let n8 = neighbors8(h, w);
    let nregions = region.iter().max().map(|m| *m as usize + 1).unwrap_or(0);
    let mut region_cells: Vec<Vec<u32>> = vec![Vec::new(); nregions];
    for (u, &r) in region.iter().enumerate() {
        region_cells[r as usize].push(u as u32);
    }
    for _ in 0..iterations {
        let cr = rng.range(radius, h - 1 - radius);
        let cc = rng.range(radius, w - 1 - radius);
        let mut affected: Vec<u32> = Vec::new();
        for r in cr - radius..=cr + radius {
            for c in cc - radius..=cc + radius {
                affected.push((r * w + c) as u32);
            }
        }
        if let Some(nv) = local_resolve(h, w, &n8, region, &region_cells, value, &affected, rng) {
            for (u, v) in nv {
                value[u as usize] = v;
            }
        }
    }
}

/// Run the reshape local search in place. `region` and `value` must describe
/// a valid layout (e.g. from `construct`).
pub fn reshape(
    h: usize,
    w: usize,
    region: &mut Vec<u32>,
    value: &mut Vec<u8>,
    rng: &mut Rng,
    iterations: usize,
) {
    let n = h * w;
    let n8 = neighbors8(h, w);
    let nregions = region.iter().max().map(|m| *m as usize + 1).unwrap_or(0);
    let mut region_cells: Vec<Vec<u32>> = vec![Vec::new(); nregions];
    for (u, &r) in region.iter().enumerate() {
        region_cells[r as usize].push(u as u32);
    }
    let mut size: Vec<u32> = region_cells.iter().map(|c| c.len() as u32).collect();

    for _ in 0..iterations {
        let u = rng.below(n) as u32;
        let a = region[u as usize];
        let on = orth_neighbors(h, w, u);
        let move_to: Vec<u32> = on
            .iter()
            .copied()
            .filter(|&v| region[v as usize] != a)
            .map(|v| region[v as usize])
            .filter(|b| size[*b as usize] < 5)
            .collect();
        let do_swap = move_to.is_empty() || rng.chance(35);

        if !do_swap && !move_to.is_empty() && size[a as usize] > 1 {
            // Move u from region a to a random adjacent region b.
            let b = *move_to.get(rng.below(move_to.len())).unwrap();
            // Connectivity of a \ {u}.
            let rest: Vec<u32> = region_cells[a as usize]
                .iter()
                .copied()
                .filter(|&x| x != u)
                .collect();
            if !connected(h, w, &rest) {
                continue;
            }
            // Apply structurally.
            region[u as usize] = b;
            region_cells[a as usize].retain(|&x| x != u);
            region_cells[b as usize].push(u);
            size[a as usize] -= 1;
            size[b as usize] += 1;
            let mut affected: Vec<u32> = region_cells[a as usize].clone();
            affected.extend_from_slice(&region_cells[b as usize]);
            match local_resolve(h, w, &n8, region, &region_cells, value, &affected, rng) {
                Some(nv) => {
                    for (u, v) in nv {
                        value[u as usize] = v;
                    }
                }
                None => {
                    // Revert.
                    region[u as usize] = a;
                    region_cells[b as usize].retain(|&x| x != u);
                    region_cells[a as usize].push(u);
                    size[a as usize] += 1;
                    size[b as usize] -= 1;
                }
            }
        } else {
            // Swap u with a cell v of an adjacent region.
            let cands: Vec<u32> = on
                .iter()
                .copied()
                .filter(|&v| region[v as usize] != a)
                .collect();
            if cands.is_empty() {
                continue;
            }
            let v = cands[rng.below(cands.len())];
            let b = region[v as usize];
            // After swap: a gets v, b gets u. Check connectivity.
            let a_new: Vec<u32> = region_cells[a as usize]
                .iter()
                .copied()
                .filter(|&x| x != u)
                .chain(std::iter::once(v))
                .collect();
            let b_new: Vec<u32> = region_cells[b as usize]
                .iter()
                .copied()
                .filter(|&x| x != v)
                .chain(std::iter::once(u))
                .collect();
            if !connected(h, w, &a_new) || !connected(h, w, &b_new) {
                continue;
            }
            region[u as usize] = b;
            region[v as usize] = a;
            region_cells[a as usize] = a_new;
            region_cells[b as usize] = b_new;
            let mut affected: Vec<u32> = region_cells[a as usize].clone();
            affected.extend_from_slice(&region_cells[b as usize]);
            match local_resolve(h, w, &n8, region, &region_cells, value, &affected, rng) {
                Some(nv) => {
                    for (u, v) in nv {
                        value[u as usize] = v;
                    }
                }
                None => {
                    region[u as usize] = a;
                    region[v as usize] = b;
                    // restore cell lists
                    let mut ra: Vec<u32> = region_cells[a as usize]
                        .iter()
                        .copied()
                        .filter(|&x| x != v)
                        .chain(std::iter::once(u))
                        .collect();
                    ra.sort_unstable();
                    let mut rb: Vec<u32> = region_cells[b as usize]
                        .iter()
                        .copied()
                        .filter(|&x| x != u)
                        .chain(std::iter::once(v))
                        .collect();
                    rb.sort_unstable();
                    region_cells[a as usize] = ra;
                    region_cells[b as usize] = rb;
                }
            }
        }
    }
}
