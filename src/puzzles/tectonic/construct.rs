//! Constructive layout generation (guaranteed-valid partition + witness).
//!
//! Base pattern: the grid is tiled into 2x2 blocks, each holding the periodic
//! 4-colouring {1,2,3,4}:
//!
//! ```text
//! 1 2 1 2 ...
//! 3 4 3 4 ...
//! ```
//!
//! which is a proper King's-colouring. A *transform* picks a size-4 block A,
//! moves its 4-cell into an edge-adjacent size-4 block B and recolours it 5
//! (allowed only if no neighbouring 5 exists): A becomes a valid size-3
//! region {1,2,3}, B a valid size-5 region {1,2,3,4,5}. This yields a mix of
//! size-3/4/5 regions with a valid witness in O(N), no search required.
//!
//! Requires even height and width (the 100x100 target is even).

use super::model::Board;
use super::rng::Rng;

pub fn construct(
    h: usize,
    w: usize,
    rng: &mut Rng,
    transform_fraction: f64,
) -> Result<(Board, Vec<u8>), String> {
    if h % 2 != 0 || w % 2 != 0 {
        return Err(format!(
            "constructive layout requires even height and width, got {}x{}",
            h, w
        ));
    }
    let n = h * w;
    let bw = w / 2;
    // Base periodic 4-colouring (a proper King's-colouring; the reshape pass
    // afterwards diversifies shapes and values).
    let mut value = vec![0u8; n];
    for r in 0..h {
        for c in 0..w {
            value[r * w + c] = ((r % 2) * 2 + (c % 2) + 1) as u8;
        }
    }
    let block_of = |u: usize| -> usize { ((u / w) / 2) * bw + (u % w) / 2 };

    let nblocks = (h / 2) * bw;
    let mut cells: Vec<Vec<u32>> = vec![Vec::new(); nblocks];
    for u in 0..n {
        cells[block_of(u)].push(u as u32);
    }
    let mut size: Vec<u32> = vec![4; nblocks];

    // Build a Board once to reuse its King's-neighbour tables.
    let mut region = vec![0u32; n];
    for (rid, cs) in cells.iter().enumerate() {
        for &u in cs {
            region[u as usize] = rid as u32;
        }
    }
    let board0 = Board::new(h, w, region);

    // Transforms: move a 4-cell into an edge-adjacent size-4 block, recolour 5.
    let target = (nblocks as f64 * transform_fraction) as usize;
    let mut blocks: Vec<usize> = (0..nblocks).collect();
    rng.shuffle(&mut blocks);
    let mut done = 0usize;
    for a in blocks {
        if done >= target {
            break;
        }
        if size[a] != 4 {
            continue;
        }
        let c4 = match cells[a].iter().find(|&&u| value[u as usize] == 4) {
            Some(&u) => u as usize,
            None => continue,
        };
        // The new 5 must not touch an existing 5.
        if board0.neighbors8[c4].iter().any(|&x| value[x as usize] == 5) {
            continue;
        }
        let (r4, cc4) = (c4 / w, c4 % w);
        let mut cands: Vec<usize> = Vec::new();
        for &nb in &board0.neighbors8[c4] {
            let b = block_of(nb as usize);
            if b == a || size[b] != 4 {
                continue;
            }
            let (rn, cn) = (nb as usize / w, nb as usize % w);
            if rn.abs_diff(r4) + cn.abs_diff(cc4) == 1 {
                cands.push(b);
            }
        }
        if cands.is_empty() {
            continue;
        }
        let b = cands[rng.below(cands.len())];
        cells[a].retain(|&u| u as usize != c4);
        cells[b].push(c4 as u32);
        value[c4] = 5;
        size[a] = 3;
        size[b] = 5;
        done += 1;
    }

    let mut region = vec![0u32; n];
    for (rid, cs) in cells.iter().enumerate() {
        for &u in cs {
            region[u as usize] = rid as u32;
        }
    }
    let board = Board::new(h, w, region);
    debug_assert!(board.is_valid_solution(&value));
    Ok((board, value))
}
