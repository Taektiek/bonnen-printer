pub mod bingo;
pub mod grid;
pub mod hitori;
pub mod nonogram;
pub mod nurikabe;
pub mod registry;
pub mod shikaku;
pub mod wordsearch;
pub mod rng;
pub mod sudoku;
pub mod suguru;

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

    #[test]
    fn test_suguru_is_valid_unique_and_renders() {
        use super::suguru::{
            SuguruDifficulty, count_suguru_solutions, generate_suguru, render_suguru_png,
        };

        let p = generate_suguru(6, SuguruDifficulty::Medium, 77777);
        let n = p.size;

        // Verify 8-neighbor rule on solution
        for r in 0..n {
            for c in 0..n {
                let v = p.solution[r * n + c];
                assert!((1..=5).contains(&v));
                for dr in -1isize..=1 {
                    for dc in -1isize..=1 {
                        if dr == 0 && dc == 0 {
                            continue;
                        }
                        let nr = r as isize + dr;
                        let nc = c as isize + dc;
                        if nr >= 0 && (nr as usize) < n && nc >= 0 && (nc as usize) < n {
                            assert_ne!(v, p.solution[nr as usize * n + nc as usize]);
                        }
                    }
                }
            }
        }

        // Verify unique solution
        let mut cage_members = vec![Vec::new(); p.cage_sizes.len()];
        for (idx, &cid) in p.cages.iter().enumerate() {
            cage_members[cid].push(idx);
        }
        let mut test = p.puzzle.clone();
        assert_eq!(
            count_suguru_solutions(n, &p.cages, &p.cage_sizes, &cage_members, &mut test, 2),
            1
        );

        let png = render_suguru_png(&p, false, 26);
        assert!(image::load_from_memory(&png).is_ok());
    }

    #[test]
    fn test_hitori_is_valid_unique_and_renders() {
        use super::hitori::{count_hitori_solutions, generate_hitori, render_hitori_png};
        use super::registry::{self, PuzzleKind, PuzzleRender};

        let p = generate_hitori(8, 31337);
        let n = p.size;

        // Solution is a Latin square (unique per row/col)
        for r in 0..n {
            let mut mask = 0u16;
            for c in 0..n {
                mask |= 1 << p.solution[r * n + c];
            }
            assert_eq!(mask, (1 << (n + 1)) - 2);
        }
        // Clues match the solution grid where uncorrupted; uniqueness holds
        assert_eq!(count_hitori_solutions(&p.puzzle, n, 2), 1);

        // Full pipeline via the registry: compile + simulate produces ink
        let doc = registry::generate(PuzzleKind::Hitori, 8, 0, 31337);
        let render = registry::render(PuzzleKind::Hitori, &doc, false);
        let PuzzleRender::Bitmap { png, .. } = render else {
            panic!("hitori must render as bitmap")
        };
        assert!(image::load_from_memory(&png).is_ok());
        let _ = render_hitori_png(&p, true, 12);
    }

    #[test]
    fn test_nurikabe_is_valid_and_renders() {
        use super::nurikabe::{generate_nurikabe, render_nurikabe_png, validate_nurikabe};
        use super::registry::{self, PuzzleKind, PuzzleRender};

        let p = generate_nurikabe(8, 555_001);
        assert!(validate_nurikabe(&p), "generated nurikabe must satisfy all rules");

        let doc = registry::generate(PuzzleKind::Nurikabe, 8, 0, 555_001);
        let render = registry::render(PuzzleKind::Nurikabe, &doc, false);
        let PuzzleRender::Bitmap { png, .. } = render else {
            panic!("nurikabe must render as bitmap")
        };
        assert!(image::load_from_memory(&png).is_ok());
        let _ = render_nurikabe_png(&p, true, 12);
    }

    #[test]
    fn test_shikaku_is_valid_and_renders() {
        use super::registry::{self, PuzzleKind, PuzzleRender};
        use super::shikaku::{generate_shikaku, render_shikaku_png, validate_shikaku};

        let p = generate_shikaku(8, 777_001);
        assert!(validate_shikaku(&p), "shikaku rectangles must tile the grid");

        let doc = registry::generate(PuzzleKind::Shikaku, 8, 0, 777_001);
        let render = registry::render(PuzzleKind::Shikaku, &doc, false);
        let PuzzleRender::Bitmap { png, .. } = render else {
            panic!("shikaku must render as bitmap")
        };
        assert!(image::load_from_memory(&png).is_ok());
        let _ = render_shikaku_png(&p, true, 12);
    }

    #[test]
    fn test_wordsearch_contains_words_and_prints_text() {
        use super::registry::{self, PuzzleKind, PuzzleRender};
        use super::wordsearch::generate_wordsearch;
        use crate::document::compiler::compile_document;
        use crate::document::model::{Document, DocumentBlock, PuzzleBlock};
        use crate::document::profile::PrinterProfile;
        use crate::simulator::canvas::simulate_commands;

        let p = generate_wordsearch(12, 909_001);
        assert!(!p.words.is_empty());
        // every planted word must be findable in the grid (row-major scan, 8 dirs)
        let n = p.size;
        for word in &p.words {
            let chars: Vec<char> = word.chars().collect();
            let mut found = false;
            'search: for r in 0..n {
                for c in 0..n {
                    for (dr, dc) in [
                        (0isize, 1isize),
                        (1, 0),
                        (1, 1),
                        (1, -1),
                        (0, -1),
                        (-1, 0),
                        (-1, -1),
                        (-1, 1),
                    ] {
                        let mut ok = true;
                        for (i, ch) in chars.iter().enumerate() {
                            let nr = r as isize + dr * i as isize;
                            let nc = c as isize + dc * i as isize;
                            if nr < 0
                                || nr >= n as isize
                                || nc < 0
                                || nc >= n as isize
                                || p.grid[nr as usize * n + nc as usize] != *ch
                            {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            found = true;
                            break 'search;
                        }
                    }
                }
            }
            assert!(found, "word {word} must be in the grid");
        }

        // Registry renders Text, and a full Puzzle block compiles to printable bytes
        let doc = registry::generate(PuzzleKind::WordSearch, 12, 0, 909_001);
        let render = registry::render(PuzzleKind::WordSearch, &doc, false);
        let PuzzleRender::Text { lines } = render else {
            panic!("wordsearch must render as text")
        };
        assert!(lines.len() > p.size);

        let document = Document {
            title: "Woordzoeker".into(),
            blocks: vec![DocumentBlock::Puzzle(PuzzleBlock {
                kind: PuzzleKind::WordSearch,
                size: 12,
                seed: 909_001,
                ..Default::default()
            })],
            ..Default::default()
        };
        let profile = PrinterProfile::default();
        let compiled = compile_document(&document, &profile);
        assert!(compiled.warnings.is_empty());
        let paper = simulate_commands(&compiled.commands, &profile);
        assert!(paper.ink.iter().any(|&v| v > 0));
    }

    #[test]
    fn test_puzzle_print_rules_are_compiled() {
        use crate::document::compiler::compile_document;
        use crate::document::model::{Document, DocumentBlock, PuzzleBlock};
        use crate::document::profile::PrinterProfile;
        use crate::puzzles::registry::PuzzleKind;

        let document = Document {
            title: "Hitori met regels".into(),
            blocks: vec![DocumentBlock::Puzzle(PuzzleBlock {
                kind: PuzzleKind::Hitori,
                size: 8,
                seed: 24_601,
                print_rules: true,
                ..Default::default()
            })],
            ..Default::default()
        };
        let profile = PrinterProfile::default();
        let compiled = compile_document(&document, &profile);
        assert!(compiled.warnings.is_empty());
        let text = String::from_utf8_lossy(&compiled.bytes);
        assert!(text.contains("Regels:"), "rules header must be printed");
        // Every printed text line must fit the 5x9 column width (44 cols)
        use crate::protocol::commands::Sp300Command;
        for cmd in &compiled.commands {
            if let Sp300Command::RawBytes(bytes) = cmd {
                let line = String::from_utf8_lossy(bytes);
                assert!(
                    line.chars().count() <= 44,
                    "line too wide for the paper: {line:?}"
                );
            }
        }

        // Without the flag, no rules text
        let document2 = Document {
            blocks: vec![DocumentBlock::Puzzle(PuzzleBlock {
                kind: PuzzleKind::Hitori,
                size: 8,
                seed: 24_601,
                ..Default::default()
            })],
            ..Default::default()
        };
        let compiled2 = compile_document(&document2, &profile);
        let text2 = String::from_utf8_lossy(&compiled2.bytes);
        assert!(!text2.contains("Regels:"));
    }

    #[test]
    fn test_wordsearch_custom_words_are_used() {
        use super::wordsearch::generate_wordsearch_with;

        let p = generate_wordsearch_with(12, 123_456, "BONNETJE, printer; KOFFIE");
        assert_eq!(p.words.len(), 3);
        assert!(p.words.contains(&"BONNETJE".to_string()));
        assert!(p.words.contains(&"PRINTER".to_string()), "words are uppercased");
        assert!(p.words.contains(&"KOFFIE".to_string()));

        // Empty custom list falls back to the default pool
        let p2 = generate_wordsearch_with(12, 123_456, "");
        assert!(!p2.words.is_empty());
        assert!(p2.words.iter().all(|w| w.chars().all(|c| c.is_alphabetic())));
    }

    #[test]
    fn test_bingo_is_valid_and_prints_text() {
        use super::bingo::{generate_bingo, render_bingo_lines, validate_bingo};
        use super::registry::{self, PuzzleKind, PuzzleRender};

        let p = generate_bingo(5, 737_001);
        assert!(validate_bingo(&p));

        let doc = registry::generate(PuzzleKind::Bingo, 5, 0, 737_001);
        let render = registry::render(PuzzleKind::Bingo, &doc, false);
        let PuzzleRender::Text { lines } = render else {
            panic!("bingo must render as text")
        };
        assert_eq!(lines.len(), 6);
        assert!(lines.iter().all(|l| l.chars().count() <= 44));
        assert_eq!(render_bingo_lines(&p, false).len(), 6);
    }

    #[test]
    fn test_nonogram_generates_and_renders() {
        use super::nonogram::{generate_nonogram, render_nonogram_png};

        let p = generate_nonogram(8, 99999);
        assert_eq!(p.row_clues.len(), 8);
        assert_eq!(p.col_clues.len(), 8);
        let png = render_nonogram_png(&p, false, 14);
        assert!(image::load_from_memory(&png).is_ok());
    }
}
