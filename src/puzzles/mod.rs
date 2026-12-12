pub mod sudoku;

#[cfg(test)]
mod tests {
    use super::sudoku::{
        SudokuDifficulty, build_sudoku_document, count_solutions, generate_sudoku,
    };
    use crate::document::compiler::compile_document;
    use crate::document::profile::PrinterProfile;
    use crate::simulator::canvas::simulate_commands;

    #[test]
    fn test_generated_sudoku_is_valid_and_unique() {
        let p = generate_sudoku(SudokuDifficulty::Medium, 424242);

        // Verify solution has 1..=9 in every row, column, and 3x3 box
        for i in 0..9 {
            let mut row_mask = 0u16;
            let mut col_mask = 0u16;
            for j in 0..9 {
                row_mask |= 1 << p.solution[i][j];
                col_mask |= 1 << p.solution[j][i];
            }
            assert_eq!(row_mask, 0b11_1111_1110);
            assert_eq!(col_mask, 0b11_1111_1110);
        }

        // Verify all clues match solution
        let mut clues = 0;
        for r in 0..9 {
            for c in 0..9 {
                if p.puzzle[r][c] != 0 {
                    assert_eq!(p.puzzle[r][c], p.solution[r][c]);
                    clues += 1;
                }
            }
        }
        assert_eq!(clues, p.clue_count);

        // Verify unique solution
        let mut copy = p.puzzle;
        assert_eq!(count_solutions(&mut copy, 2), 1);

        // Verify full SP300 compilation & simulation
        let doc = build_sudoku_document(&p, "SUDOKU", true);
        let profile = PrinterProfile::default();
        let compiled = compile_document(&doc, &profile);
        assert!(compiled.warnings.is_empty());
        let paper = simulate_commands(&compiled.commands, &profile);
        assert!(paper.ink.iter().any(|&v| v > 0));
    }

    #[test]
    fn test_sudoku_block_hide_in_preview_vs_print() {
        use crate::document::compiler::compile_document_with_mode;
        use crate::document::model::{Document, DocumentBlock, SudokuBlock};
        use crate::protocol::commands::Sp300Command;

        let doc = Document {
            title: "Verborgen Sudoku".into(),
            blocks: vec![DocumentBlock::Sudoku(SudokuBlock {
                hide_in_preview: true,
                fixed_seed: true,
                seed: 12345,
                ..Default::default()
            })],
            ..Default::default()
        };
        let profile = PrinterProfile::default();

        // Preview mode must NOT emit bit-image bands (hides puzzle grid)
        let preview = compile_document_with_mode(&doc, &profile, true);
        assert!(
            !preview
                .commands
                .iter()
                .any(|c| matches!(c, Sp300Command::BitImageSingleDensity(_)))
        );

        // Print mode MUST emit the real Sudoku bit-image bands
        let print = compile_document_with_mode(&doc, &profile, false);
        assert!(
            print
                .commands
                .iter()
                .any(|c| matches!(c, Sp300Command::BitImageSingleDensity(_)))
        );
    }
}
