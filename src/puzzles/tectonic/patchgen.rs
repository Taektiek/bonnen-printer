//! Patch-local generation ("patches" method):
//!
//! 1. Partition & fill each core patch independently (constructive 2x2 base +
//!    transforms + local reshape), in parallel -> per-patch valid witness.
//! 2. Seam reconciliation: re-solve border corridors until no King's clashes
//!    remain across patch seams, so the global witness is valid everywhere.
//! 3. Light global reshape to blur patch-border artifacts.
//! 4. Per-patch clue erasure (local deductive carving inside each patch).
//! 5. Cross-seam carving: drop border clues using deductions spanning both
//!    sides of the seam (radius-R window straddling the seam).
//! 6. Shared tail: balance, repair, uniqueness, grading (large::finish_tail).

use super::construct::construct;
use super::generate::Puzzle;
use super::large::{carve_patch, finish_tail, LargeConfig};
use super::model::Board;
use super::patch::{patches, window_board, window_clues, Patch};
use super::rng::Rng;
use super::reshape::{local_resolve_pub, reshape};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Per-core constructive partition + witness, run in parallel over cores.
fn partition_fill_cores(
    h: usize,
    w: usize,
    cfg: &LargeConfig,
    seed: u64,
) -> (Vec<u32>, Vec<u8>) {
    let cores = patches(h, w, cfg.core, 0); // halo 0: window == core
    let mut region = vec![0u32; h * w];
    let mut value = vec![0u8; h * w];
    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for (i, p) in cores.iter().enumerate() {
            handles.push(s.spawn(move || {
                let mut rng = Rng::new(seed ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                let ch = p.r1 - p.r0 + 1;
                let cw = p.c1 - p.c0 + 1;
                let (b, sol) = construct(ch, cw, &mut rng, 0.6).expect("even core dims");
                (p.r0, p.c0, ch, cw, b.region, sol)
            }));
        }
        for hnd in handles {
            let (r0, c0, ch, cw, reg, sol) = hnd.join().unwrap();
            for r in 0..ch {
                for c in 0..cw {
                    let g = (r0 + r) * w + (c0 + c);
                    region[g] = reg[r * cw + c] + region_offset(r0, c0, w, cfg.core);
                    value[g] = sol[r * cw + c];
                }
            }
        }
    });
    (region, value)
}

fn region_offset(r0: usize, c0: usize, w: usize, core: usize) -> u32 {
    // Global region id offset so regions from different cores never collide:
    // use the core index as a high multiplier.
    let pi = r0 / core;
    let pj = c0 / core;
    let ncols = (w + core - 1) / core;
    (pi * ncols + pj) as u32 * 10_000
}

/// Reconcile cross-seam King's clashes by re-solving border corridors with
/// interior cells held fixed. Returns true when the witness is globally valid.
fn reconcile_seams(
    h: usize,
    w: usize,
    region: &[u32],
    value: &mut Vec<u8>,
    _cfg: &LargeConfig,
    rng: &mut Rng,
) -> bool {
    let n8: Vec<Vec<u32>> = {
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
                            nb[u as usize].push((rr as usize * w + cc as usize) as u32);
                        }
                    }
                }
            }
        }
        nb
    };
    let nregions = region.iter().max().map(|m| *m as usize + 1).unwrap_or(0);
    let mut region_cells: Vec<Vec<u32>> = vec![Vec::new(); nregions];
    for (u, &r) in region.iter().enumerate() {
        region_cells[r as usize].push(u as u32);
    }
    let clashes = |value: &[u8]| -> Vec<u32> {
        let mut bad = Vec::new();
        for u in 0..h * w {
            for &v in &n8[u] {
                if value[v as usize] == value[u] {
                    bad.push(u as u32);
                    break;
                }
            }
        }
        bad
    };
    for radius in [2usize, 3, 4, 6] {
        for _ in 0..20 {
            let bad = clashes(value);
            if bad.is_empty() {
                return true;
            }
            // Corridor around each clashing cell.
            let mut affected: Vec<u32> = Vec::new();
            for &u in &bad {
                let (r, c) = (u as usize / w, u as usize % w);
                for rr in r.saturating_sub(radius)..=(r + radius).min(h - 1) {
                    for cc in c.saturating_sub(radius)..=(c + radius).min(w - 1) {
                        let g = (rr * w + cc) as u32;
                        if !affected.contains(&g) {
                            affected.push(g);
                        }
                    }
                }
            }
            if affected.len() > 400 {
                // too big; try smaller radius on next outer loop
                continue;
            }
            if let Some(nv) = local_resolve_pub(h, w, &n8, region, &region_cells, value, &affected, rng) {
                for (u, v) in nv {
                    value[u as usize] = v;
                }
            } else {
                break; // try larger radius
            }
        }
    }
    clashes(value).is_empty()
}

/// Cross-seam carving: for each clue cell near a patch seam, tentatively drop it
/// and test with a radius-R window straddling the seam (clues from BOTH sides
/// visible via the global flags). Keep the removal iff the target is deduced.
fn carve_seams(
    board: &Board,
    flags: &[AtomicBool],
    solution: &[u8],
    cfg: &LargeConfig,
    rng: &mut Rng,
) -> (usize, usize) {
    let h = board.h;
    let w = board.w;
    let core = cfg.core;
    // seam candidate cells: within distance 2 of a core boundary
    let mut cands: Vec<u32> = Vec::new();
    for u in 0..h * w {
        let (r, c) = (u / w, u % w);
        let near_r = (r % core >= core - 2 || r % core < 2) && r % core != 0 || (r % core == 0);
        let _ = near_r;
        let dist_r = (r % core).min(core - 1 - (r % core));
        let dist_c = (c % core).min(core - 1 - (c % core));
        if dist_r <= 2 || dist_c <= 2 {
            cands.push(u as u32);
        }
    }
    rng.shuffle(&mut cands);
    let radius = cfg.halo + 2;
    let mut trials = 0usize;
    let mut removed = 0usize;
    for g in cands {
        if !flags[g as usize].load(Ordering::Relaxed) {
            continue;
        }
        let (r, c) = ((g as usize) / w, (g as usize) % w);
        let p = Patch {
            r0: r,
            c0: c,
            r1: r,
            c1: c,
            wr0: r.saturating_sub(radius),
            wc0: c.saturating_sub(radius),
            wr1: (r + radius).min(h - 1),
            wc1: (c + radius).min(w - 1),
        };
        flags[g as usize].store(false, Ordering::Relaxed);
        trials += 1;
        let (sub, map) = window_board(board, &p);
        let win_sol: Vec<u8> = map.iter().map(|&gg| solution[gg as usize]).collect();
        let clues = window_clues(board, &map, flags, solution);
        let st = super::deductive::deductive_solve(&sub, &clues, cfg.max_tier);
        let ww = p.wc1 - p.wc0 + 1;
        let lg = ((r - p.wr0) * ww + (c - p.wc0)) as u32;
        let ok = !st.contradiction && st.value_of(lg) == Some(win_sol[lg as usize]);
        if ok {
            removed += 1;
        } else {
            flags[g as usize].store(true, Ordering::Relaxed);
        }
    }
    (trials, removed)
}

pub fn generate_patches(
    h: usize,
    w: usize,
    seed: u64,
    cfg: &LargeConfig,
) -> Result<Puzzle, String> {
    generate_patches_traced(h, w, seed, cfg).map(|(p, _)| p)
}

/// Like generate_patches, but also returns the witness values captured right
/// after per-core fill, BEFORE seam reconciliation (used by the explain
/// page to show real cross-seam clashes).
pub fn generate_patches_traced(
    h: usize,
    w: usize,
    seed: u64,
    cfg: &LargeConfig,
) -> Result<(Puzzle, Vec<u8>), String> {
    let t0 = Instant::now();
    if h % 2 != 0 || w % 2 != 0 {
        return Err("patch method requires even height and width".to_string());
    }
    let mut rng = Rng::new(seed);

    // 1. Partition & fill each core patch in parallel.
    let tp = Instant::now();
    let (mut region, mut value) = partition_fill_cores(h, w, cfg, seed);
    let partition_ms = tp.elapsed().as_millis();
    let pre_seam = value.clone();

    // 2. Seam reconciliation: fix cross-seam King's clashes via corridor
    //    re-solves holding interiors fixed.
    let ts = Instant::now();
    if !reconcile_seams(h, w, &region, &mut value, cfg, &mut rng) {
        return Err("seam reconciliation failed".to_string());
    }
    // 3. Light global reshape to blur patch-border artifacts (moves may cross
    //    seams; local_resolve re-solves both affected regions).
    reshape(h, w, &mut region, &mut value, &mut rng, cfg.reshape_iters_per_cell * h * w);
    let board = Board::new(h, w, region);
    if !board.is_valid_solution(&value) {
        return Err("witness invalid after reshape".to_string());
    }
    // Small boards: re-roll the witness with budgeted randomized solving so
    // values don't keep the period-2 constructive pattern.
    if h * w <= 400 {
        let rr = super::exact::solve_random_budgeted(&board, &mut rng, 3000, 300);
        if std::env::var("TEC_DEBUG").is_ok() { eprintln!("[dbg] rewitness small: {}", rr.is_some()); }
        if let Some(s) = rr {
            if std::env::var("TEC_DEBUG").is_ok() {
                let mut seen = std::collections::HashSet::new();
                for r in 0..=h-3 { for c in 0..=w-3 {
                    let mut k = Vec::new();
                    for i in 0..3 { for j in 0..3 { k.push(s[(r+i)*w+c+j]); } }
                    seen.insert(k);
                }}
                eprintln!("[dbg] re-rolled diversity={:.3}", seen.len() as f64 / ((h-2)*(w-2)) as f64);
            }
            value = s;
        }
        debug_assert!(board.is_valid_solution(&value));
    }
    let witness_ms = ts.elapsed().as_millis();

    // 4. Per-patch clue erasure (parallel, race-free private halos).
    let ps = patches(h, w, cfg.core, cfg.halo);
    let flags: Vec<AtomicBool> = (0..board.n()).map(|_| AtomicBool::new(true)).collect();
    let tc = Instant::now();
    let workers = cfg.workers.max(1).min(ps.len());
    let (trials, removed) = std::thread::scope(|s| {
        let board_ref = &board;
        let flags_ref = &flags;
        let sol_ref = &value;
        let mut handles = Vec::new();
        for tid in 0..workers {
            let mine: Vec<&Patch> = ps
                .iter()
                .enumerate()
                .filter(|(i, _)| i % workers == tid)
                .map(|(_, p)| p)
                .collect();
            let cfg_tier = cfg.max_tier;
            handles.push(s.spawn(move || {
                let mut rng = Rng::new(seed ^ (tid as u64).wrapping_mul(0xA076_1D64_78BD_642F));
                let mut t = 0usize;
                let mut r = 0usize;
                for p in mine {
                    let (a, b) = carve_patch(board_ref, p, flags_ref, sol_ref, cfg_tier, &mut rng);
                    t += a;
                    r += b;
                }
                (t, r)
            }));
        }
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .fold((0usize, 0usize), |(a, b), (c, d)| (a + c, b + d))
    });

    // 5. Cross-seam local deductive carving (sequential; windows straddle seams).
    let tseam = Instant::now();
    let (strials, sremoved) = carve_seams(&board, &flags, &value, cfg, &mut rng);
    let seam_ms = tseam.elapsed().as_millis();
    let carve_ms = tc.elapsed().as_millis() + seam_ms;

    // 6. Shared tail: balance, repair, uniqueness, grading.
    let mut p = finish_tail(
        board,
        value,
        flags,
        cfg,
        seed,
        t0,
        partition_ms + witness_ms,
        carve_ms,
        trials + strials,
        removed + sremoved,
    )?;
    p.stats.partition_ms = partition_ms;
    p.stats.witness_ms = witness_ms;
    if std::env::var("TEC_DEBUG").is_ok() {
        let mut seen = std::collections::HashSet::new();
        for r in 0..=h-3 { for c in 0..=w-3 {
            let mut k = Vec::new();
            for i in 0..3 { for j in 0..3 { k.push(p.solution[(r+i)*w+c+j]); } }
            seen.insert(k);
        }}
        eprintln!("[dbg] final solution diversity={:.3}", seen.len() as f64 / ((h-2)*(w-2)) as f64);
    }
    Ok((p, pre_seam))
}
