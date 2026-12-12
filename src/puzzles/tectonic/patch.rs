//! Patch decomposition: the H x W grid is split into core patches of
//! B x B cells; each patch gets a working halo of width `halo`, giving a
//! window sub-board of up to (B+2*halo)^2 cells on which carving trials and
//! localized uniqueness checks run in parallel.

use super::model::Board;

#[derive(Clone, Copy, Debug)]
pub struct Patch {
    /// Core cell range (inclusive): rows [r0, r1], cols [c0, c1].
    pub r0: usize,
    pub c0: usize,
    pub r1: usize,
    pub c1: usize,
    /// Window range (inclusive), core expanded by halo and clamped.
    pub wr0: usize,
    pub wc0: usize,
    pub wr1: usize,
    pub wc1: usize,
}

impl Patch {
    pub fn core_cells(&self, w: usize) -> Vec<u32> {
        let mut v = Vec::new();
        for r in self.r0..=self.r1 {
            for c in self.c0..=self.c1 {
                v.push((r * w + c) as u32);
            }
        }
        v
    }
}

pub fn patches(h: usize, w: usize, core: usize, halo: usize) -> Vec<Patch> {
    let mut out = Vec::new();
    let mut r0 = 0;
    while r0 < h {
        let r1 = (r0 + core - 1).min(h - 1);
        let mut c0 = 0;
        while c0 < w {
            let c1 = (c0 + core - 1).min(w - 1);
            out.push(Patch {
                r0,
                c0,
                r1,
                c1,
                wr0: r0.saturating_sub(halo),
                wc0: c0.saturating_sub(halo),
                wr1: (r1 + halo).min(h - 1),
                wc1: (c1 + halo).min(w - 1),
            });
            c0 = c1 + 1;
        }
        r0 = r1 + 1;
    }
    out
}

/// Extract the window sub-board of `patch` from the global board.
/// Returns (sub-board, map from sub-cell index -> global cell index).
/// True region sizes are preserved even for regions cut by the boundary.
pub fn window_board(board: &Board, p: &Patch) -> (Board, Vec<u32>) {
    let wh = p.wr1 - p.wr0 + 1;
    let ww = p.wc1 - p.wc0 + 1;
    let mut map = vec![0u32; wh * ww];
    let mut region_sub = vec![0u32; wh * ww];
    // Remap global region ids to local ids.
    let mut remap = vec![u32::MAX; board.region_size.len()];
    let mut next = 0u32;
    for i in 0..wh * ww {
        let r = p.wr0 + i / ww;
        let c = p.wc0 + i % ww;
        let g = (r * board.w + c) as u32;
        map[i] = g;
        let gr = board.region[g as usize];
        if remap[gr as usize] == u32::MAX {
            remap[gr as usize] = next;
            next += 1;
        }
        region_sub[i] = remap[gr as usize];
    }
    let n_local = next as usize;
    let region_size: Vec<u32> = (0..n_local)
        .map(|lr| board.region_size[remap.iter().position(|&x| x == lr as u32).unwrap()])
        .collect();
    let mut region_cells: Vec<Vec<u32>> = vec![Vec::new(); n_local];
    for (i, &lr) in region_sub.iter().enumerate() {
        region_cells[lr as usize].push(i as u32);
    }
    let sub = Board::new_sized(wh, ww, region_sub, region_size, region_cells);
    (sub, map)
}

/// Extract the clues of the window from global clue flags + solution.
pub fn window_clues(
    board: &Board,
    map: &[u32],
    clue_flags: &[std::sync::atomic::AtomicBool],
    solution: &[u8],
) -> Vec<Option<u8>> {
    let _ = board;
    map.iter()
        .map(|&g| {
            if clue_flags[g as usize].load(std::sync::atomic::Ordering::Relaxed) {
                Some(solution[g as usize])
            } else {
                None
            }
        })
        .collect()
}
