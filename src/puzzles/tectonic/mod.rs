//! Adapted from the external tectonic-rs generator (std-only, no deps).
//! Modules copied verbatim except `crate::` rewritten to `super::`.

#![allow(dead_code)]

pub mod band;
pub mod carve;
pub mod construct;
pub mod cpsolve;
pub mod deductive;
pub mod exact;
pub mod generate;
pub mod large;
pub mod model;
pub mod partition;
pub mod patch;
pub mod patchgen;
pub mod reshape;
pub mod rng;
pub mod tall;

#[cfg(test)]

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression: construct + reshape + value_shuffle must keep the witness
    /// solution valid on a tall board (checks against a freshly built Board,
    /// since `board.region` is mutated in place by reshape).
    #[test]
    fn witness_stays_valid_after_reshape_on_tall_board() {
        let mut rng = rng::Rng::new(77777);
        let (mut board, mut solution) = construct::construct(24, 6, &mut rng, 0.6).unwrap();
        assert!(board.is_valid_solution(&solution));
        reshape::reshape(24, 6, &mut board.region, &mut solution, &mut rng, 100 * 144);
        reshape::value_shuffle(24, 6, &board.region, &mut solution, &mut rng, 20 * 144);
        let b = model::Board::new(24, 6, board.region.clone());
        assert!(b.is_valid_solution(&solution));
    }
}
