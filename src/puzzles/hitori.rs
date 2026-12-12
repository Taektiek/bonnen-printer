//! Hitori: shade cells so no unshaded number repeats in any row or column.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::grid::GridRenderer;
use super::rng::Rng;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HitoriPuzzle {
    pub size: usize,
    /// Solved (all-unshaded) Latin grid the puzzle was derived from.
    pub solution: Vec<u8>,
    /// Given numbers (row-major); duplicates are the puzzle's challenge.
    pub puzzle: Vec<u8>,
    pub seed: u64,
}

static CACHE: OnceLock<Mutex<HashMap<(usize, u64), HitoriPuzzle>>> = OnceLock::new();

pub fn generate_hitori_cached(size: usize, seed: u64) -> HitoriPuzzle {
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(p) = g.get(&(size, seed)) {
            return p.clone();
        }
    }
    let p = generate_hitori(size, seed);
    if let Ok(mut g) = cache.lock() {
        if g.len() > 64 {
            g.clear();
        }
        g.insert((size, seed), p.clone());
    }
    p
}

/// Count solutions (shaded/unshaded assignment) up to `limit`.
pub fn count_hitori_solutions(puzzle: &[u8], size: usize, limit: usize) -> usize {
    let n = size;
    let mut row_used = vec![0u16; n];
    let mut col_used = vec![0u16; n];
    let mut shaded = vec![false; n * n];
    let mut count = 0usize;

    fn unshaded_connected(shaded: &[bool], n: usize) -> bool {
        // Flood fill from the first unshaded cell; all unshaded must be reachable.
        let start = match shaded.iter().position(|&s| !s) {
            Some(i) => i,
            None => return true, // fully shaded is not allowed to be the only option; treat as connected
        };
        let mut seen = vec![false; n * n];
        let mut stack = vec![start];
        seen[start] = true;
        let mut unshaded = 0usize;
        let mut reached = 0usize;
        for &s in shaded.iter() {
            if !s {
                unshaded += 1;
            }
        }
        while let Some(idx) = stack.pop() {
            reached += 1;
            let r = idx as isize / n as isize;
            let c = idx as isize % n as isize;
            for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                let nr = r + dr;
                let nc = c + dc;
                if nr >= 0 && nr < n as isize && nc >= 0 && nc < n as isize {
                    let ni = nr as usize * n + nc as usize;
                    if !shaded[ni] && !seen[ni] {
                        seen[ni] = true;
                        stack.push(ni);
                    }
                }
            }
        }
        reached == unshaded
    }

    fn bt(
        idx: usize,
        puzzle: &[u8],
        n: usize,
        row_used: &mut Vec<u16>,
        col_used: &mut Vec<u16>,
        shaded: &mut Vec<bool>,
        count: &mut usize,
        limit: usize,
    ) {
        if *count >= limit {
            return;
        }
        if idx == n * n {
            // Rules: no two shaded cells orthogonally adjacent, unshaded connected
            for i in 0..n * n {
                if shaded[i] {
                    let r = i / n;
                    let c = i % n;
                    if c + 1 < n && shaded[i + 1] {
                        return;
                    }
                    if r + 1 < n && shaded[i + n] {
                        return;
                    }
                }
            }
            if unshaded_connected(shaded, n) {
                *count += 1;
            }
            return;
        }
        let r = idx / n;
        let c = idx % n;
        let v = puzzle[idx];
        // Option 1: leave unshaded (value must be unique in its row/col so far)
        if (row_used[r] & (1 << v)) == 0 && (col_used[c] & (1 << v)) == 0 {
            row_used[r] |= 1 << v;
            col_used[c] |= 1 << v;
            bt(idx + 1, puzzle, n, row_used, col_used, shaded, count, limit);
            row_used[r] &= !(1 << v);
            col_used[c] &= !(1 << v);
        }
        // Option 2: shade the cell (if not orthogonally adjacent to a shaded cell)
        let mut ok = true;
        if c > 0 && shaded[idx - 1] {
            ok = false;
        }
        if r > 0 && shaded[idx - n] {
            ok = false;
        }
        if ok {
            shaded[idx] = true;
            bt(idx + 1, puzzle, n, row_used, col_used, shaded, count, limit);
            shaded[idx] = false;
        }
    }

    bt(
        0, puzzle, n, &mut row_used, &mut col_used, &mut shaded, &mut count, limit,
    );
    count
}

pub fn generate_hitori(size: usize, seed: u64) -> HitoriPuzzle {
    let n = size.clamp(6, 10);
    let mut rng = Rng::new(seed);

    // Base Latin square, then shuffle rows/columns/symbols
    let mut solution = vec![0u8; n * n];
    for r in 0..n {
        for c in 0..n {
            solution[r * n + c] = ((r + c) % n + 1) as u8;
        }
    }
    let mut rows: Vec<usize> = (0..n).collect();
    let mut cols: Vec<usize> = (0..n).collect();
    let mut syms: Vec<u8> = (1..=n as u8).collect();
    rng.shuffle(&mut rows);
    rng.shuffle(&mut cols);
    rng.shuffle(&mut syms);
    let mut grid = vec![0u8; n * n];
    for r in 0..n {
        for c in 0..n {
            grid[rows[r] * n + cols[c]] = syms[solution[r * n + c] as usize - 1];
        }
    }

    // Corrupt cells one at a time, each time copying the value of another cell
    // in the same row (a guaranteed duplicate that forces shading). Stop as soon
    // as the puzzle has exactly one solution; revert a change only if it makes
    // the grid unsolvable.
    let mut puzzle = grid.clone();
    'outer: for _pass in 0..12 {
        let mut order: Vec<usize> = (0..n * n).collect();
        rng.shuffle(&mut order);
        for idx in order {
            let r = idx / n;
            let c = idx % n;
            let other_c = (c + 1 + rng.gen_range(n - 1)) % n;
            let v = grid[r * n + other_c];
            if v == puzzle[idx] {
                continue;
            }
            let original = puzzle[idx];
            puzzle[idx] = v;
            let c = count_hitori_solutions(&puzzle, n, 2);
            if c == 0 {
                puzzle[idx] = original;
            } else if c == 1 {
                break 'outer;
            }
        }
    }
    debug_assert_eq!(count_hitori_solutions(&puzzle, n, 2), 1);

    HitoriPuzzle {
        size: n,
        solution: grid,
        puzzle,
        seed,
    }
}

/// Render the puzzle grid: digits, shaded cells in the solution view.
pub fn render_hitori_png(p: &HitoriPuzzle, show_solution: bool, cell_px: u32) -> Vec<u8> {
    let mut g = GridRenderer::new(p.size, cell_px);
    for r in 0..p.size {
        for c in 0..p.size {
            let idx = r * p.size + c;
            if show_solution {
                // Shade exactly the cells whose value differs from the Latin solution
                if p.puzzle[idx] != p.solution[idx] {
                    g.fill_cell(r, c);
                } else {
                    g.digit(r, c, p.puzzle[idx]);
                }
            } else {
                g.digit(r, c, p.puzzle[idx]);
            }
        }
    }
    g.to_png()
}
