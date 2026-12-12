//! Phase 3: deduction-guided clue carving.
//!
//! Start with every cell given as a clue; try removing clues in a random
//! order, keeping a removal only if the deductive solver still determines
//! every cell (sound rules => unique solution).

use super::deductive::deductive_solve;
use super::model::Board;
use super::rng::Rng;

pub struct CarveOutcome {
    /// clue[u] == true iff cell u is given.
    pub clue: Vec<bool>,
    pub trials: usize,
    pub removed: usize,
}

pub fn carve(board: &Board, solution: &[u8], rng: &mut Rng, max_tier: u8) -> CarveOutcome {
    let n = board.n();
    let mut clue = vec![true; n];
    let mut order: Vec<u32> = (0..n as u32).collect();
    rng.shuffle(&mut order);

    let mut trials = 0usize;
    let mut removed = 0usize;
    for p in order {
        clue[p as usize] = false;
        trials += 1;
        let clues: Vec<Option<u8>> = (0..n)
            .map(|u| if clue[u] { Some(solution[u]) } else { None })
            .collect();
        let st = deductive_solve(board, &clues, max_tier);
        let ok = st.solved
            && !st.contradiction
            && (0..n).all(|u| st.value_of(u as u32) == Some(solution[u]));
        if ok {
            removed += 1;
        } else {
            clue[p as usize] = true;
        }
    }
    CarveOutcome {
        clue,
        trials,
        removed,
    }
}
