//! Core board model: grid, regions, King's neighborhoods, propagation.

pub const MAX_REGION: u32 = 5;

#[derive(Clone)]
pub struct Board {
    pub h: usize,
    pub w: usize,
    /// region id per cell index (u = r * w + c)
    pub region: Vec<u32>,
    /// size of each region
    pub region_size: Vec<u32>,
    /// cells of each region
    pub region_cells: Vec<Vec<u32>>,
    /// King's (8-) neighbors per cell
    pub neighbors8: Vec<Vec<u32>>,
}

impl Board {
    /// Build a Board from a region assignment. `region` must cover all cells.
    pub fn new(h: usize, w: usize, region: Vec<u32>) -> Board {
        let n_regions = region.iter().max().map(|m| *m as usize + 1).unwrap_or(0);
        let mut region_cells: Vec<Vec<u32>> = vec![Vec::new(); n_regions];
        for (u, &r) in region.iter().enumerate() {
            region_cells[r as usize].push(u as u32);
        }
        let region_size: Vec<u32> = region_cells.iter().map(|c| c.len() as u32).collect();
        Board::new_sized(h, w, region, region_size, region_cells)
    }

    /// Build a Board with explicit region sizes/cells. Used for window
    /// sub-boards where a region may be cut by the window boundary: the
    /// *true* region size must be preserved even though only the in-window
    /// cells appear in `region_cells`.
    pub fn new_sized(
        h: usize,
        w: usize,
        region: Vec<u32>,
        region_size: Vec<u32>,
        region_cells: Vec<Vec<u32>>,
    ) -> Board {
        let n = h * w;
        assert_eq!(region.len(), n);
        for (u, &r) in region.iter().enumerate() {
            assert!(
                region_size[r as usize] >= 1 && region_size[r as usize] <= MAX_REGION,
                "region {} of cell {} has invalid size {}",
                r,
                u,
                region_size[r as usize]
            );
        }
        // Precompute King's neighborhoods.
        let mut neighbors8: Vec<Vec<u32>> = vec![Vec::with_capacity(8); n];
        for r in 0..h {
            for c in 0..w {
                let u = (r * w + c) as u32;
                for dr in -1i32..=1 {
                    for dc in -1i32..=1 {
                        if dr == 0 && dc == 0 {
                            continue;
                        }
                        let rr = r as i32 + dr;
                        let cc = c as i32 + dc;
                        if rr >= 0 && rr < h as i32 && cc >= 0 && cc < w as i32 {
                            neighbors8[u as usize].push((rr as usize * w + cc as usize) as u32);
                        }
                    }
                }
            }
        }
        Board {
            h,
            w,
            region,
            region_size,
            region_cells,
            neighbors8,
        }
    }

    pub fn n(&self) -> usize {
        self.h * self.w
    }

    #[inline]
    pub fn cell(&self, r: usize, c: usize) -> u32 {
        (r * self.w + c) as u32
    }

    #[inline]
    pub fn row_col(&self, u: u32) -> (usize, usize) {
        let u = u as usize;
        (u / self.w, u % self.w)
    }

    /// Full bitmask of legal values {1..=size} for cell u.
    #[inline]
    pub fn full_domain(&self, u: u32) -> u8 {
        let s = self.region_size[self.region[u as usize] as usize];
        let mut m = 0u8;
        for d in 0..s as u8 {
            m |= 1 << d;
        }
        m
    }

    /// Check that `sol` is a valid complete assignment for this board.
    pub fn is_valid_solution(&self, sol: &[u8]) -> bool {
        let n = self.n();
        if sol.len() != n {
            return false;
        }
        for u in 0..n {
            let v = sol[u];
            let s = self.region_size[self.region[u] as usize];
            if v < 1 || v as u32 > s {
                return false;
            }
        }
        // All-different within each region.
        for cells in &self.region_cells {
            for i in 0..cells.len() {
                for j in i + 1..cells.len() {
                    if sol[cells[i] as usize] == sol[cells[j] as usize] {
                        return false;
                    }
                }
            }
        }
        // King's non-equality.
        for u in 0..n {
            for &v in &self.neighbors8[u] {
                if sol[u] == sol[v as usize] {
                    return false;
                }
            }
        }
        true
    }

    /// Check structural validity of the partition itself:
    /// regions are 4-connected, sizes in 1..=MAX_REGION, full cover.
    pub fn partition_is_valid(&self) -> bool {
        for cells in &self.region_cells {
            if cells.is_empty() || cells.len() as u32 > MAX_REGION {
                return false;
            }
            // 4-connectivity via flood fill from first cell.
            let mut seen = vec![false; self.n()];
            let mut stack = vec![cells[0]];
            seen[cells[0] as usize] = true;
            let mut count = 0usize;
            while let Some(u) = stack.pop() {
                count += 1;
                let (r, c) = self.row_col(u);
                for (dr, dc) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let rr = r as isize + dr;
                    let cc = c as isize + dc;
                    if rr >= 0 && rr < self.h as isize && cc >= 0 && cc < self.w as isize {
                        let v = (rr as usize * self.w + cc as usize) as u32;
                        if !seen[v as usize] && self.region[v as usize] == self.region[u as usize] {
                            seen[v as usize] = true;
                            stack.push(v);
                        }
                    }
                }
            }
            if count != cells.len() {
                return false;
            }
        }
        true
    }
}

/// Remove `bit` from `domains[w]`; returns true if a contradiction (empty domain)
/// occurred. Pushes newly-singleton cells onto `stack` for further propagation.
#[inline]
fn eliminate(domains: &mut [u8], w: u32, bit: u8, stack: &mut Vec<u32>) -> bool {
    let dw = &mut domains[w as usize];
    if *dw & bit != 0 {
        *dw &= !bit;
        if *dw == 0 {
            return true;
        }
        if dw.count_ones() == 1 {
            stack.push(w);
        }
    }
    false
}

/// Singleton propagation (naked singles): every cell whose domain is a singleton
/// forbids that value in its region peers and King's neighbors.
/// Returns false on contradiction.
pub fn propagate(board: &Board, domains: &mut Vec<u8>, stack: &mut Vec<u32>) -> bool {
    while let Some(u) = stack.pop() {
        let du = domains[u as usize];
        if du == 0 || du.count_ones() != 1 {
            continue;
        }
        let reg = board.region[u as usize] as usize;
        for &w in &board.region_cells[reg] {
            if w != u && eliminate(domains, w, du, stack) {
                return false;
            }
        }
        for &w in &board.neighbors8[u as usize] {
            if eliminate(domains, w, du, stack) {
                return false;
            }
        }
    }
    true
}

/// Initialize domains from clues: given clues are singletons, unknowns full.
pub fn init_domains(board: &Board, clues: &[Option<u8>]) -> Vec<u8> {
    (0..board.n())
        .map(|u| match clues[u] {
            Some(v) => 1u8 << (v - 1),
            None => board.full_domain(u as u32),
        })
        .collect()
}
