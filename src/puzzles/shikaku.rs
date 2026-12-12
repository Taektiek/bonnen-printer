//! Shikaku: divide the grid into rectangles, each containing exactly one clue
//! whose number equals the rectangle's area.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::grid::GridRenderer;
use super::rng::Rng;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShikakuPuzzle {
    pub size: usize,
    /// Solution rectangles as (row, col, width, height).
    pub rects: Vec<(usize, usize, usize, usize)>,
    /// Clues as (row, col, area), one per rectangle.
    pub clues: Vec<(usize, usize, usize)>,
    pub seed: u64,
}

static CACHE: OnceLock<Mutex<HashMap<(usize, u64), ShikakuPuzzle>>> = OnceLock::new();

pub fn generate_shikaku_cached(size: usize, seed: u64) -> ShikakuPuzzle {
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(p) = g.get(&(size, seed)) {
            return p.clone();
        }
    }
    let p = generate_shikaku(size, seed);
    if let Ok(mut g) = cache.lock() {
        if g.len() > 64 {
            g.clear();
        }
        g.insert((size, seed), p.clone());
    }
    p
}

pub fn generate_shikaku(size: usize, seed: u64) -> ShikakuPuzzle {
    let n = size.clamp(6, 10);
    let mut rng = Rng::new(seed);

    // Greedy random rectangle tiling of the grid
    let mut occupied = vec![false; n * n];
    let mut rects: Vec<(usize, usize, usize, usize)> = Vec::new();
    loop {
        let empty: Vec<usize> = (0..n * n).filter(|&i| !occupied[i]).collect();
        if empty.is_empty() {
            break;
        }
        let start = empty[rng.gen_range(empty.len())];
        let r = start / n;
        let c = start % n;
        // max extents from (r, c)
        let mut max_w = 1;
        while c + max_w < n && !occupied[r * n + c + max_w] {
            max_w += 1;
        }
        let mut max_h = 1;
        while r + max_h < n && !occupied[(r + max_h) * n + c] {
            max_h += 1;
        }
        let w = 1 + rng.gen_range(max_w);
        let h = 1 + rng.gen_range(max_h);
        // shrink until the whole rectangle is empty
        let mut w = w;
        let mut h = h;
        loop {
            let mut fits = true;
            'check: for rr in r..r + h {
                for cc in c..c + w {
                    if occupied[rr * n + cc] {
                        fits = false;
                        break 'check;
                    }
                }
            }
            if fits {
                break;
            }
            if w > 1 && rng.gen_range(2) == 0 {
                w -= 1;
            } else if h > 1 {
                h -= 1;
            } else {
                w = 1;
                h = 1;
                break;
            }
        }
        for rr in r..r + h {
            for cc in c..c + w {
                occupied[rr * n + cc] = true;
            }
        }
        rects.push((r, c, w, h));
    }

    // One clue per rectangle at a random cell inside it
    let mut clues = Vec::new();
    for &(r, c, w, h) in &rects {
        let rr = r + rng.gen_range(h);
        let cc = c + rng.gen_range(w);
        clues.push((rr, cc, w * h));
    }

    ShikakuPuzzle {
        size: n,
        rects,
        clues,
        seed,
    }
}

/// Validate: rectangles tile the grid exactly and each clue matches its rect area.
pub fn validate_shikaku(p: &ShikakuPuzzle) -> bool {
    let n = p.size;
    let mut cover = vec![0u8; n * n];
    for &(r, c, w, h) in &p.rects {
        if r + h > n || c + w > n {
            return false;
        }
        for rr in r..r + h {
            for cc in c..c + w {
                cover[rr * n + cc] += 1;
            }
        }
    }
    if cover.iter().any(|&v| v != 1) {
        return false;
    }
    if p.clues.len() != p.rects.len() {
        return false;
    }
    for &(cr, cc, area) in &p.clues {
        let inside = p
            .rects
            .iter()
            .any(|&(r, c, w, h)| cr >= r && cr < r + h && cc >= c && cc < c + w && w * h == area);
        if !inside {
            return false;
        }
    }
    true
}

pub fn render_shikaku_png(p: &ShikakuPuzzle, show_solution: bool, cell_px: u32) -> Vec<u8> {
    let mut g = GridRenderer::new(p.size, cell_px);
    if show_solution {
        for &(r, c, w, h) in &p.rects {
            g.rect_border(r, c, w, h);
        }
    }
    for &(r, c, area) in &p.clues {
        if area >= 10 {
            g.digits2(r, c, area as u16);
        } else {
            g.digit(r, c, area as u8);
        }
    }
    g.to_png()
}
