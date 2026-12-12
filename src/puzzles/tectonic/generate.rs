//! Full single-board generation pipeline:
//! partition -> witness -> carve -> exact uniqueness verification -> grade.

use super::carve::carve;
use super::construct::construct;
use super::deductive::deductive_solve;
use super::exact::solve;
use super::model::Board;
use super::reshape::reshape;
use super::rng::Rng;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    pub fn as_str(&self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Medium => "medium",
            Difficulty::Hard => "hard",
        }
    }
}

pub struct GenStats {
    pub attempts: usize,
    pub partition_ms: u128,
    pub witness_ms: u128,
    pub reshape_ms: u128,
    pub carve_ms: u128,
    pub verify_ms: u128,
    pub total_ms: u128,
    pub trials: usize,
    pub removed: usize,
    pub tier_counts: [u32; 5],
    pub max_tier: u8,
}

pub struct Puzzle {
    pub board: Board,
    pub clues: Vec<Option<u8>>,
    pub solution: Vec<u8>,
    pub difficulty: Difficulty,
    pub stats: GenStats,
}

impl Puzzle {
    pub fn clue_count(&self) -> usize {
        self.clues.iter().filter(|c| c.is_some()).count()
    }

    pub fn clue_pct(&self) -> f64 {
        100.0 * self.clue_count() as f64 / self.board.n() as f64
    }

    /// Hand-rolled JSON serialization (no external deps).
    pub fn to_json(&self) -> String {
        let b = &self.board;
        let grid2d = |f: &dyn Fn(usize, usize) -> String| -> String {
            let mut rows = Vec::new();
            for r in 0..b.h {
                let cells: Vec<String> = (0..b.w).map(|c| f(r, c)).collect();
                rows.push(format!("[{}]", cells.join(",")));
            }
            format!("[{}]", rows.join(","))
        };
        let regions = grid2d(&|r, c| format!("{}", b.region[b.cell(r, c) as usize]));
        let clues = grid2d(&|r, c| match self.clues[b.cell(r, c) as usize] {
            Some(v) => format!("{}", v),
            None => "0".to_string(),
        });
        let solution = grid2d(&|r, c| format!("{}", self.solution[b.cell(r, c) as usize]));
        let tiers = format!(
            "[{},{},{},{}]",
            self.stats.tier_counts[1],
            self.stats.tier_counts[2],
            self.stats.tier_counts[3],
            self.stats.tier_counts[4]
        );
        format!(
            "{{\"height\":{},\"width\":{},\"max_region\":5,\"regions\":{},\"clues\":{},\"solution\":{},\"difficulty\":\"{}\",\"clue_pct\":{:.2},\"max_tier\":{},\"tier_counts\":{}}}",
            b.h,
            b.w,
            regions,
            clues,
            solution,
            self.difficulty.as_str(),
            self.clue_pct(),
            self.stats.max_tier,
            tiers
        )
    }
}

/// Generate one puzzle. Retries partition+witness up to `max_attempts` times.
pub fn generate(h: usize, w: usize, seed: u64, max_tier: u8, max_attempts: usize) -> Result<Puzzle, String> {
    let t0 = Instant::now();
    for attempt in 0..max_attempts {
        let mut rng = Rng::new(seed.wrapping_add((attempt as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)));

        let tp = Instant::now();
        let (mut board, mut solution) = match construct(h, w, &mut rng, 0.6) {
            Ok(x) => x,
            Err(_) => continue, // odd dimensions: constructive layout needs even h,w
        };
        // Organic reshape: break the periodic 2x2-block fingerprint.
        let tr = Instant::now();
        reshape(h, w, &mut board.region, &mut solution, &mut rng, 30 * h * w);
        let reshape_ms = tr.elapsed().as_millis();
        board = Board::new(h, w, board.region.clone());
        debug_assert!(board.is_valid_solution(&solution));
        let partition_ms = tp.elapsed().as_millis();
        let witness_ms = 0u128; // witness comes free with the constructive layout

        let tc = Instant::now();
        let carved = carve(&board, &solution, &mut rng, max_tier);
        let carve_ms = tc.elapsed().as_millis();

        let clues: Vec<Option<u8>> = (0..board.n())
            .map(|u| if carved.clue[u] { Some(solution[u]) } else { None })
            .collect();

        // Phase 4: exact uniqueness verification (count up to 2).
        let tv = Instant::now();
        let res = solve(&board, &clues, 2);
        let verify_ms = tv.elapsed().as_millis();
        if res.count != 1 {
            continue; // not unique (should not happen when carving fully solves); retry
        }

        // Phase 5: grade by re-running the deductive solver on the final clues.
        let st = deductive_solve(&board, &clues, max_tier);
        debug_assert!(st.solved && !st.contradiction);
        let difficulty = match st.max_tier {
            0..=2 => Difficulty::Easy,
            3 => Difficulty::Medium,
            _ => Difficulty::Hard,
        };

        return Ok(Puzzle {
            board,
            clues,
            solution,
            difficulty,
            stats: GenStats {
                attempts: attempt + 1,
                partition_ms,
                witness_ms,
                reshape_ms,
                carve_ms,
                verify_ms,
                total_ms: t0.elapsed().as_millis(),
                trials: carved.trials,
                removed: carved.removed,
                tier_counts: st.tier_counts,
                max_tier: st.max_tier,
            },
        });
    }
    Err(format!(
        "failed to generate a unique puzzle for {}x{} seed {} after {} attempts",
        h, w, seed, max_attempts
    ))
}
