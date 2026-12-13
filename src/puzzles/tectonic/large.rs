//! Large-board pipeline (Milestone 2/3): global constructive witness +
//! reshape, then patch-parallel clue carving and localized UNSAT uniqueness
//! verification across 20x20 cores with a halo, using std::thread::scope.

use super::construct::construct;
use super::deductive::deductive_solve;
use super::exact::has_alternative;
use super::generate::{Difficulty, GenStats, Puzzle};
use super::model::Board;
use super::patch::{patches, window_board, window_clues, Patch};
use super::reshape::reshape;
use super::rng::Rng;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub struct LargeConfig {
    pub max_tier: u8,
    pub core: usize,
    pub halo: usize,
    pub workers: usize,
    pub reshape_iters_per_cell: usize,
    /// Run the exact per-patch UNSAT uniqueness check (slow at scale).
    /// When false, uniqueness rests on the global deductive full-solve with
    /// sound rules (Tiers 1-4), which the repair loop guarantees.
    pub exact_verify: bool,
}

impl Default for LargeConfig {
    fn default() -> Self {
        LargeConfig {
            max_tier: 4,
            core: 20,
            halo: 6,
            workers: 8,
            reshape_iters_per_cell: 100,
            exact_verify: false,
        }
    }
}

/// Carve the core cells of one patch against a PRIVATE copy of the clue
/// flags in which every halo cell stays clued. This makes the carving
/// order-independent and race-free: each thread only mutates its own
/// patch's core cells, and halo cells always count as given (as in the
/// sequential row-major order, where later patches' halos are still clued).
/// Returns (trials, removed) and writes the final core flags into `flags`.
pub(crate) fn carve_patch(
    board: &Board,
    p: &Patch,
    flags: &[AtomicBool],
    solution: &[u8],
    max_tier: u8,
    rng: &mut Rng,
) -> (usize, usize) {
    let (sub, map) = window_board(board, p);
    let win_sol: Vec<u8> = map.iter().map(|&g| solution[g as usize]).collect();
    let ww = p.wc1 - p.wc0 + 1;
    let local_of = |g: u32| -> u32 {
        let (r, c) = ((g as usize) / board.w, (g as usize) % board.w);
        ((r - p.wr0) * ww + (c - p.wc0)) as u32
    };
    // Private flag vector: halo cells forced to "clue", core cells mutable.
    let mut local: Vec<bool> = map
        .iter()
        .map(|&g| {
            let (r, c) = ((g as usize) / board.w, (g as usize) % board.w);
            let in_core = r >= p.r0 && r <= p.r1 && c >= p.c0 && c <= p.c1;
            !in_core || flags[g as usize].load(Ordering::Relaxed)
        })
        .collect();
    let mut order = p.core_cells(board.w);
    rng.shuffle(&mut order);
    let mut trials = 0usize;
    let mut removed = 0usize;
    for g in order {
        let li = local_of(g) as usize;
        if !local[li] {
            continue;
        }
        local[li] = false;
        trials += 1;
        let clues: Vec<Option<u8>> = map
            .iter()
            .enumerate()
            .map(|(i, &gg)| if local[i] { Some(solution[gg as usize]) } else { None })
            .collect();
        let st = deductive_solve(&sub, &clues, max_tier);
        let lp = local_of(g);
        let ok = !st.contradiction && st.value_of(lp) == Some(win_sol[lp as usize]);
        if ok {
            removed += 1;
        } else {
            local[li] = true;
        }
    }
    // Commit core flags back to the shared vector.
    for g in p.core_cells(board.w) {
        let li = local_of(g) as usize;
        flags[g as usize].store(local[li], Ordering::Relaxed);
    }
    (trials, removed)
}

/// Clue-density stats over `block` x `block` blocks: (min, avg, max) fraction
/// of cells that are clues.
pub fn density_stats(clues: &[Option<u8>], h: usize, w: usize, block: usize) -> (f64, f64, f64) {
    let mut min = 1.0f64;
    let mut max = 0.0f64;
    let mut sum = 0.0f64;
    let mut nblocks = 0.0f64;
    let mut r = 0;
    while r < h {
        let mut c = 0;
        while c < w {
            let r1 = (r + block).min(h);
            let c1 = (c + block).min(w);
            let mut cnt = 0usize;
            let mut tot = 0usize;
            for rr in r..r1 {
                for cc in c..c1 {
                    tot += 1;
                    if clues[rr * w + cc].is_some() {
                        cnt += 1;
                    }
                }
            }
            let d = cnt as f64 / tot as f64;
            min = min.min(d);
            max = max.max(d);
            sum += d;
            nblocks += 1.0;
            c += block;
        }
        r += block;
    }
    (min, sum / nblocks, max)
}

/// One balance round: find blocks whose clue density exceeds `threshold`,
/// and re-attempt clue removal for cells in those blocks using a wider halo
/// (longer-range deductions) and a fresh shuffle. Returns clues removed.
fn balance_round(
    board: &Board,
    flags: &[AtomicBool],
    solution: &[u8],
    max_tier: u8,
    block: usize,
    threshold: f64,
    halo: usize,
    rng: &mut Rng,
    workers: usize,
) -> usize {
    let h = board.h;
    let w = board.w;
    // Collect clue cells in overly dense blocks.
    let mut cells: Vec<u32> = Vec::new();
    let mut r = 0;
    while r < h {
        let mut c = 0;
        while c < w {
            let r1 = (r + block).min(h);
            let c1 = (c + block).min(w);
            let mut cnt = 0usize;
            let mut tot = 0usize;
            for rr in r..r1 {
                for cc in c..c1 {
                    tot += 1;
                    if flags[rr * w + cc].load(Ordering::Relaxed) {
                        cnt += 1;
                    }
                }
            }
            if cnt as f64 / tot as f64 > threshold {
                for rr in r..r1 {
                    for cc in c..c1 {
                        let g = (rr * w + cc) as u32;
                        if flags[g as usize].load(Ordering::Relaxed) {
                            cells.push(g);
                        }
                    }
                }
            }
            c += block;
        }
        r += block;
    }
    if cells.is_empty() {
        return 0;
    }
    // Race-free waves: assign each candidate cell to its home patch and run
    // the same 4-color patch waves as carving, so concurrent windows never
    // share mutable flags.
    let core = 20usize.max(1);
    let ncols = (w + core - 1) / core;
    let home = |g: u32| -> usize {
        let (r, c) = ((g as usize) / w, (g as usize) % w);
        (r / core) * ncols + (c / core)
    };
    let base_seed = rng.next_u64();
    let workers = workers.max(1);
    std::thread::scope(|s| {
        let board_ref = board;
        let flags_ref = flags;
        let sol_ref = solution;
        let mut total = 0usize;
        for wave in 0..4 {
            let mut handles = Vec::new();
            for tid in 0..workers {
                let mine: Vec<u32> = cells
                    .iter()
                    .copied()
                    .enumerate()
                    .filter(|(i, g)| {
                        let pi = home(*g) / ncols;
                        let pj = home(*g) % ncols;
                        (pi % 2) * 2 + (pj % 2) == wave && i % workers == tid
                    })
                    .map(|(_, g)| g)
                    .collect();
                if mine.is_empty() {
                    continue;
                }
                handles.push(s.spawn(move || {
                    let mut rng = Rng::new(
                        0xBA1A
                            ^ ((wave * 977 + tid) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                            ^ base_seed,
                    );
                    let mut removed = 0usize;
                    let mut order = mine;
                    rng.shuffle(&mut order);
                    for g in order {
                        if !flags_ref[g as usize].load(Ordering::Relaxed) {
                            continue;
                        }
                        let (r, c) = ((g as usize) / w, (g as usize) % w);
                        let p = Patch {
                            r0: r,
                            c0: c,
                            r1: r,
                            c1: c,
                            wr0: r.saturating_sub(halo),
                            wc0: c.saturating_sub(halo),
                            wr1: (r + halo).min(h - 1),
                            wc1: (c + halo).min(w - 1),
                        };
                        flags_ref[g as usize].store(false, Ordering::Relaxed);
                        let (sub, map) = window_board(board_ref, &p);
                        let win_sol: Vec<u8> = map.iter().map(|&gg| sol_ref[gg as usize]).collect();
                        let clues = window_clues(board_ref, &map, flags_ref, sol_ref);
                        let st = deductive_solve(&sub, &clues, max_tier);
                        let ww = p.wc1 - p.wc0 + 1;
                        let local_g = ((r - p.wr0) * ww + (c - p.wc0)) as u32;
                        let ok = !st.contradiction
                            && st.value_of(local_g) == Some(win_sol[local_g as usize]);
                        if ok {
                            removed += 1;
                        } else {
                            flags_ref[g as usize].store(true, Ordering::Relaxed);
                        }
                    }
                    removed
                }));
            }
            for h in handles {
                total += h.join().unwrap();
            }
        }
        total
    })
}

/// Localized uniqueness check for one patch, repairing by re-adding clues on
/// differing cells until the patch is UNSAT under the nogood. Returns true if
/// the patch is unique (possibly after repairs).
fn verify_patch(board: &Board, p: &Patch, flags: &[AtomicBool], solution: &[u8]) -> bool {
    let (sub, map) = window_board(board, p);
    let win_sol: Vec<u8> = map.iter().map(|&g| solution[g as usize]).collect();
    let ww = p.wc1 - p.wc0 + 1;
    let core_local: Vec<u32> = p
        .core_cells(board.w)
        .iter()
        .map(|&g| {
            let (r, c) = ((g as usize) / board.w, (g as usize) % board.w);
            ((r - p.wr0) * ww + (c - p.wc0)) as u32
        })
        .collect();
    for _ in 0..16 {
        let clues = window_clues(board, &map, flags, solution);
        match has_alternative(&sub, &clues, &win_sol, &core_local) {
            None => return true,
            Some(alt) => {
                // Re-add clues on differing core cells.
                for &lc in &core_local {
                    if alt[lc as usize] != win_sol[lc as usize] {
                        let g = map[lc as usize];
                        flags[g as usize].store(true, Ordering::Relaxed);
                    }
                }
            }
        }
    }
    false
}

pub fn generate_large(
    h: usize,
    w: usize,
    seed: u64,
    cfg: &LargeConfig,
) -> Result<Puzzle, String> {
    let t0 = Instant::now();

    // Phase 1+2: constructive layout + organic reshape (global, O(N)).
    let mut rng = Rng::new(seed);
    let (mut board, mut solution) = construct(h, w, &mut rng, 0.6)?;
    let tr = Instant::now();
    reshape(
        h,
        w,
        &mut board.region,
        &mut solution,
        &mut rng,
        cfg.reshape_iters_per_cell * h * w,
    );
    super::reshape::value_shuffle(h, w, &board.region, &mut solution, &mut rng, 20 * h * w);
    let reshape_ms = tr.elapsed().as_millis();

    debug_assert!(board.is_valid_solution(&solution));
    board = Board::new(h, w, board.region.clone());
    debug_assert!(board.is_valid_solution(&solution));
    // Small boards: re-roll the witness with budgeted randomized solving so
    // values don't keep the period-2 constructive pattern.
    if h * w <= 400 {
        if let Some(s) = super::exact::solve_random_budgeted(&board, &mut rng, 3000, 300) {
            solution = s;
        }
        debug_assert!(board.is_valid_solution(&solution));
    }

    let ps = patches(h, w, cfg.core, cfg.halo);
    let _ncols = (w + cfg.core - 1) / cfg.core;
    let flags: Vec<AtomicBool> = (0..board.n()).map(|_| AtomicBool::new(true)).collect();

    // Phase 3: patch-parallel carving. Each patch carves against a private
    // flag copy with clued halos (see carve_patch), so threads never race.
    let tc = Instant::now();
    let workers = cfg.workers.max(1).min(ps.len());
    let (trials, removed) = std::thread::scope(|s| {
        let board_ref = &board;
        let flags_ref = &flags;
        let sol_ref = &solution;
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
                let mut rng =
                    Rng::new(seed ^ (tid as u64).wrapping_mul(0xA076_1D64_78BD_642F));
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
    let carve_ms = tc.elapsed().as_millis();
    if std::env::var("TEC_DEBUG").is_ok() {
        let cl: Vec<Option<u8>> = (0..board.n())
            .map(|u| if flags[u].load(Ordering::Relaxed) { Some(solution[u]) } else { None })
            .collect();
        let (mn, avg, mx) = density_stats(&cl, h, w, 10);
        eprintln!("[dbg] after carve: min={:.0}% avg={:.0}% max={:.0}%", mn * 100.0, avg * 100.0, mx * 100.0);
    }

    finish_tail(board, solution, flags, cfg, seed, t0, reshape_ms, carve_ms, trials, removed)
}

/// Shared tail: balance density, repair deductive solvability, optional exact
/// uniqueness verification, then assemble + grade the puzzle.
#[allow(clippy::too_many_arguments)]
pub fn finish_tail(
    board: Board,
    solution: Vec<u8>,
    flags: Vec<AtomicBool>,
    cfg: &LargeConfig,
    seed: u64,
    t0: Instant,
    reshape_ms: u128,
    carve_ms: u128,
    trials: usize,
    removed: usize,
) -> Result<Puzzle, String> {
    let h = board.h;
    let w = board.w;
    let mut rng = Rng::new(seed.wrapping_add(0xF17A));
    let ps = patches(h, w, cfg.core, cfg.halo);
    let workers = cfg.workers.max(1).min(ps.len());
    // Balance: even out clue density — re-attempt removals in overly dense
    // blocks with a wider halo until no block exceeds the cap.
    let tb = Instant::now();
    let mut balanced = 0usize;
    for _ in 0..12 {
        let removed_now = balance_round(
            &board,
            &flags,
            &solution,
            cfg.max_tier,
            10,
            0.80,
            cfg.halo + 6,
            &mut rng,
            workers,
        );
        balanced += removed_now;
        if removed_now == 0 {
            break;
        }
    }

    if std::env::var("TEC_DEBUG").is_ok() {
        let cl: Vec<Option<u8>> = (0..board.n())
            .map(|u| if flags[u].load(Ordering::Relaxed) { Some(solution[u]) } else { None })
            .collect();
        let (mn, avg, mx) = density_stats(&cl, h, w, 10);
        eprintln!("[dbg] after balance: min={:.0}% avg={:.0}% max={:.0}% (balanced={})", mn * 100.0, avg * 100.0, mx * 100.0, balanced);
    }

    // Repair: global deductive solve must determine every cell (no guessing).
    for _ in 0..3 {
        let clues: Vec<Option<u8>> = (0..board.n())
            .map(|u| {
                if flags[u].load(Ordering::Relaxed) {
                    Some(solution[u])
                } else {
                    None
                }
            })
            .collect();
        let st = deductive_solve(&board, &clues, cfg.max_tier);
        if st.solved {
            break;
        }
        for u in 0..board.n() {
            if st.value_of(u as u32).is_none() {
                flags[u].store(true, Ordering::Relaxed);
            }
        }
    }

    // Fill: re-add clues in overly sparse blocks so empty cells are spread
    // evenly. Adding clues never hurts uniqueness or deductive solvability.
    let mut filled = 0usize;
    {
        let block = 10;
        let floor = 0.35f64;
        let mut r = 0;
        while r < board.h {
            let mut c = 0;
            while c < board.w {
                let r1 = (r + block).min(board.h);
                let c1 = (c + block).min(board.w);
                let mut cnt = 0usize;
                let mut open: Vec<u32> = Vec::new();
                for rr in r..r1 {
                    for cc in c..c1 {
                        let g = (rr * board.w + cc) as u32;
                        if flags[g as usize].load(Ordering::Relaxed) {
                            cnt += 1;
                        } else {
                            open.push(g);
                        }
                    }
                }
                let tot = (r1 - r) * (c1 - c);
                let need = ((floor * tot as f64) as usize).saturating_sub(cnt);
                if !open.is_empty() && need > 0 {
                    rng.shuffle(&mut open);
                    for &g in open.iter().take(need) {
                        flags[g as usize].store(true, Ordering::Relaxed);
                        filled += 1;
                    }
                }
                c += block;
            }
            r += block;
        }
    }
    let _balance_ms = tb.elapsed().as_millis();
    if std::env::var("TEC_DEBUG").is_ok() {
        let cl: Vec<Option<u8>> = (0..board.n())
            .map(|u| if flags[u].load(Ordering::Relaxed) { Some(solution[u]) } else { None })
            .collect();
        let (mn, avg, mx) = density_stats(&cl, h, w, 10);
        eprintln!("[dbg] after repair+fill: min={:.0}% avg={:.0}% max={:.0}% (filled={})", mn * 100.0, avg * 100.0, mx * 100.0, filled);
    }

    // Phase 4 (optional): patch-parallel localized UNSAT uniqueness with
    // repair. Off by default: the global deductive full-solve below already
    // proves uniqueness via sound rules.
    let tv = Instant::now();
    let verify_ms = if cfg.exact_verify {
        let all_unique = std::thread::scope(|s| {
            let board_ref = &board;
            let flags_ref = &flags;
            let sol_ref = &solution;
            let mut handles = Vec::new();
            for tid in 0..workers {
                let mine: Vec<&Patch> = ps
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| i % workers == tid)
                    .map(|(_, p)| p)
                    .collect();
                handles.push(s.spawn(move || {
                    mine.iter().all(|p| verify_patch(board_ref, p, flags_ref, sol_ref))
                }));
            }
            handles.into_iter().all(|h| h.join().unwrap())
        });
        if !all_unique {
            return Err("uniqueness repair did not converge".to_string());
        }
        tv.elapsed().as_millis()
    } else {
        0
    };

    // Phase 5: assemble + grade.
    let clues: Vec<Option<u8>> = (0..board.n())
        .map(|u| {
            if flags[u].load(Ordering::Relaxed) {
                Some(solution[u])
            } else {
                None
            }
        })
        .collect();
    debug_assert!(board.is_valid_solution(&solution));
    let st = deductive_solve(&board, &clues, cfg.max_tier);
    let difficulty = match st.max_tier {
        0..=2 => Difficulty::Easy,
        3 => Difficulty::Medium,
        _ => Difficulty::Hard,
    };

    Ok(Puzzle {
        board,
        clues,
        solution,
        difficulty,
        stats: GenStats {
            attempts: 1,
            partition_ms: 0,
            witness_ms: 0,
            reshape_ms,
            carve_ms,
            verify_ms,
            total_ms: t0.elapsed().as_millis(),
            trials,
            removed: removed + balanced - filled,
            tier_counts: st.tier_counts,
            max_tier: st.max_tier,
        },
    })
}

/// Convenience for reporting: block density stats of a finished puzzle.
pub fn puzzle_density_stats(p: &Puzzle, block: usize) -> (f64, f64, f64) {
    density_stats(&p.clues, p.board.h, p.board.w, block)
}
