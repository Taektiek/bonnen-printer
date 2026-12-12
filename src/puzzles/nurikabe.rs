//! Nurikabe: white islands each contain exactly one clue equal to the island
//! size; the black sea must be connected and contain no 2×2 block.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::grid::GridRenderer;
use super::rng::Rng;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NurikabePuzzle {
    pub size: usize,
    /// `true` = white island cell, `false` = black sea.
    pub solution: Vec<bool>,
    /// Clue per cell (`Some(island_size)` at one cell per island).
    pub clues: Vec<Option<u8>>,
    pub seed: u64,
}

static CACHE: OnceLock<Mutex<HashMap<(usize, u64), NurikabePuzzle>>> = OnceLock::new();

pub fn generate_nurikabe_cached(size: usize, seed: u64) -> NurikabePuzzle {
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(p) = g.get(&(size, seed)) {
            return p.clone();
        }
    }
    let p = generate_nurikabe(size, seed);
    if let Ok(mut g) = cache.lock() {
        if g.len() > 64 {
            g.clear();
        }
        g.insert((size, seed), p.clone());
    }
    p
}

fn sea_connected(white: &[bool], n: usize) -> bool {
    let start = match white.iter().position(|&w| !w) {
        Some(i) => i,
        None => return true,
    };
    let mut seen = vec![false; n * n];
    seen[start] = true;
    let mut stack = vec![start];
    let mut sea = 0usize;
    let mut reached = 0usize;
    for &w in white.iter() {
        if !w {
            sea += 1;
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
                if !white[ni] && !seen[ni] {
                    seen[ni] = true;
                    stack.push(ni);
                }
            }
        }
    }
    reached == sea
}

fn no_2x2_sea(white: &[bool], n: usize) -> bool {
    for r in 0..n.saturating_sub(1) {
        for c in 0..n.saturating_sub(1) {
            if !white[r * n + c]
                && !white[r * n + c + 1]
                && !white[(r + 1) * n + c]
                && !white[(r + 1) * n + c + 1]
            {
                return false;
            }
        }
    }
    true
}

/// Validate that `white` with `clues` satisfies all Nurikabe rules.
pub fn validate_nurikabe(p: &NurikabePuzzle) -> bool {
    let n = p.size;
    let white = &p.solution;
    if !no_2x2_sea(white, n) || !sea_connected(white, n) {
        return false;
    }
    // Each connected white island contains exactly one clue equal to its size
    let mut seen = vec![false; n * n];
    for start in 0..n * n {
        if white[start] && !seen[start] {
            let mut stack = vec![start];
            seen[start] = true;
            let mut cells = vec![start];
            while let Some(idx) = stack.pop() {
                let r = idx / n;
                let c = idx % n;
                for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                    let nr = r as isize + dr;
                    let nc = c as isize + dc;
                    if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                        let ni = nr as usize * n + nc as usize;
                        if white[ni] && !seen[ni] {
                            seen[ni] = true;
                            stack.push(ni);
                            cells.push(ni);
                        }
                    }
                }
            }
            let clue_count = cells.iter().filter(|&&i| p.clues[i].is_some()).count();
            if clue_count != 1 {
                return false;
            }
            let clue = cells
                .iter()
                .find_map(|&i| p.clues[i])
                .expect("clue exists");
            if clue as usize != cells.len() {
                return false;
            }
        }
    }
    true
}

pub fn generate_nurikabe(size: usize, seed: u64) -> NurikabePuzzle {
    let n = size.clamp(6, 10);
    let mut rng = Rng::new(seed);

    for _attempt in 0..100 {
        // Scatter white cells, then repair rule violations until stable
        let mut white: Vec<bool> = (0..n * n).map(|_| rng.gen_range(100) < 34).collect();

        // Alternate the two repairs: no 2×2 sea, then connected sea
        for _fix in 0..n * n {
            if no_2x2_sea(&white, n) && sea_connected(&white, n) {
                break;
            }
            if !no_2x2_sea(&white, n) {
                // flip one cell in the first all-black 2×2 block
                'outer: for r in 0..n.saturating_sub(1) {
                    for c in 0..n.saturating_sub(1) {
                        if !white[r * n + c]
                            && !white[r * n + c + 1]
                            && !white[(r + 1) * n + c]
                            && !white[(r + 1) * n + c + 1]
                        {
                            let pick = rng.gen_range(4);
                            let cell = match pick {
                                0 => r * n + c,
                                1 => r * n + c + 1,
                                2 => (r + 1) * n + c,
                                _ => (r + 1) * n + c + 1,
                            };
                            white[cell] = true;
                            break 'outer;
                        }
                    }
                }
                continue;
            }
            // sea not connected: flip a white cell next to the largest sea component
            if sea_connected(&white, n) {
                break;
            }
            // find largest sea component
            let mut seen = vec![false; n * n];
            let mut best: Vec<usize> = Vec::new();
            for start in 0..n * n {
                if !white[start] && !seen[start] {
                    let mut stack = vec![start];
                    seen[start] = true;
                    let mut comp = vec![start];
                    while let Some(idx) = stack.pop() {
                        let r = idx / n;
                        let c = idx % n;
                        for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                            let nr = r as isize + dr;
                            let nc = c as isize + dc;
                            if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                                let ni = nr as usize * n + nc as usize;
                                if !white[ni] && !seen[ni] {
                                    seen[ni] = true;
                                    stack.push(ni);
                                    comp.push(ni);
                                }
                            }
                        }
                    }
                    if comp.len() > best.len() {
                        best = comp;
                    }
                }
            }
            // flip a white neighbor of the largest sea component to black
            let mut flipped = false;
            let mut neighbors: Vec<usize> = Vec::new();
            for &cell in &best {
                let r = cell / n;
                let c = cell % n;
                for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                    let nr = r as isize + dr;
                    let nc = c as isize + dc;
                    if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                        let ni = nr as usize * n + nc as usize;
                        if white[ni] {
                            neighbors.push(ni);
                        }
                    }
                }
            }
            if !neighbors.is_empty() {
                let pick = neighbors[rng.gen_range(neighbors.len())];
                white[pick] = false;
                flipped = true;
            }
            if !flipped {
                break;
            }
        }

        // Islands = connected white components; one clue per island
        let mut clues = vec![None; n * n];
        let mut seen = vec![false; n * n];
        for start in 0..n * n {
            if white[start] && !seen[start] {
                let mut stack = vec![start];
                seen[start] = true;
                let mut comp = vec![start];
                while let Some(idx) = stack.pop() {
                    let r = idx / n;
                    let c = idx % n;
                    for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                        let nr = r as isize + dr;
                        let nc = c as isize + dc;
                        if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                            let ni = nr as usize * n + nc as usize;
                            if white[ni] && !seen[ni] {
                                seen[ni] = true;
                                stack.push(ni);
                                comp.push(ni);
                            }
                        }
                    }
                }
                let pick = comp[rng.gen_range(comp.len())];
                clues[pick] = Some(comp.len() as u8);
            }
        }

        let p = NurikabePuzzle {
            size: n,
            solution: white,
            clues,
            seed,
        };
        if validate_nurikabe(&p) {
            return p;
        }
    }
    // Deterministic valid fallback: white cells on the (even, even) lattice —
    // every 2×2 block contains one white cell (no 2×2 sea), the sea stays
    // connected, and each white cell is its own size-1 island.
    let mut white = vec![false; n * n];
    let mut clues = vec![None; n * n];
    for r in 0..n {
        for c in 0..n {
            if r % 2 == 0 && c % 2 == 0 {
                white[r * n + c] = true;
                clues[r * n + c] = Some(1);
            }
        }
    }
    NurikabePuzzle {
        size: n,
        solution: white,
        clues,
        seed,
    }
}

pub fn render_nurikabe_png(p: &NurikabePuzzle, show_solution: bool, cell_px: u32) -> Vec<u8> {
    let mut g = GridRenderer::new(p.size, cell_px);
    for r in 0..p.size {
        for c in 0..p.size {
            let idx = r * p.size + c;
            if show_solution {
                if !p.solution[idx] {
                    g.fill_cell(r, c);
                }
                if let Some(n) = p.clues[idx] {
                    // draw digit inverted on white: fill white over? keep simple: digit only on white
                    g.digit(r, c, n);
                }
            } else if let Some(n) = p.clues[idx] {
                g.digit(r, c, n);
            }
        }
    }
    g.to_png()
}
