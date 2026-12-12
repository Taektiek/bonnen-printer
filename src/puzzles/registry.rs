//! Unified puzzle registry: one trait every puzzle implements, so the document
//! model, compiler and UI only ever talk to `PuzzleKind` / `PuzzleDef` and never
//! to concrete puzzle types. Adding a puzzle = new module + one enum variant +
//! one entry in `DEFS`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use super::bingo::{self, BingoPuzzle};
use super::hitori::{self, HitoriPuzzle};
use super::nonogram::{self, NonogramPuzzle};
use super::nurikabe::{self, NurikabePuzzle};
use super::shikaku::{self, ShikakuPuzzle};
use super::wordsearch::{self, WordSearchPuzzle};
use super::suguru::{self, SuguruDifficulty, SuguruPuzzle};
use super::sudoku::{self, SudokuDifficulty, SudokuPuzzle};

/// Which puzzle a `PuzzleBlock` renders. Add a variant here when adding a puzzle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PuzzleKind {
    Sudoku,
    Suguru,
    Nonogram,
    Hitori,
    Nurikabe,
    Shikaku,
    WordSearch,
    Bingo,
}

impl PuzzleKind {
    pub const ALL: &'static [PuzzleKind] = &[
        PuzzleKind::Sudoku,
        PuzzleKind::Suguru,
        PuzzleKind::Nonogram,
        PuzzleKind::Hitori,
        PuzzleKind::Nurikabe,
        PuzzleKind::Shikaku,
        PuzzleKind::WordSearch,
        PuzzleKind::Bingo,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sudoku => "Sudoku",
            Self::Suguru => "Suguru",
            Self::Nonogram => "Nonogram",
            Self::Hitori => "Hitori",
            Self::Nurikabe => "Nurikabe",
            Self::Shikaku => "Shikaku",
            Self::WordSearch => "Woordzoeker",
            Self::Bingo => "Bingo",
        }
    }

    /// Category shown as a group header in the visual puzzle picker.
    pub fn category(self) -> &'static str {
        match self {
            Self::Sudoku | Self::Suguru => "Raster",
            Self::Nonogram => "Afbeelding",
            Self::Hitori => "Getallen",
            Self::Nurikabe => "Schaduw",
            Self::Shikaku => "Vakken",
            Self::WordSearch => "Woord",
            Self::Bingo => "Tekst",
        }
    }

    /// One-line description under the preview thumbnail in the picker.
    pub fn blurb(self) -> &'static str {
        match self {
            Self::Sudoku => "9×9 rooster, 1–9 per rij/kolom/vak",
            Self::Suguru => "Langwerpig rooster: groepen met 1–5, geen gelijke buren",
            Self::Nonogram => "Vul cellen op basis van rij/kolom-cijfers",
            Self::Hitori => "Streep dubbelen weg per rij en kolom",
            Self::Nurikabe => "Eilanden met grootte-cijfers in een zee",
            Self::Shikaku => "Verdeel het rooster in rechthoeken",
            Self::WordSearch => "Zoek de woorden in het letterrooster",
            Self::Bingo => "5x5 bingokaart met B-I-N-G-O kolommen",
        }
    }
}

/// Concrete generated puzzle, one variant per `PuzzleKind`.
pub enum PuzzleDoc {
    Sudoku(SudokuPuzzle),
    Suguru(SuguruPuzzle),
    Nonogram(NonogramPuzzle),
    Hitori(HitoriPuzzle),
    Nurikabe(NurikabePuzzle),
    Shikaku(ShikakuPuzzle),
    WordSearch(WordSearchPuzzle),
    Bingo(BingoPuzzle),
}

/// How a puzzle is emitted to the printer.
pub enum PuzzleRender {
    /// Bit-image PNG plus the dot width to emit it at; optional solution image.
    Bitmap {
        png: Vec<u8>,
        width_dots: u32,
        solution: Option<(Vec<u8>, u32)>,
    },
    /// Plain text lines (for word-style puzzles that need no bitmap).
    Text { lines: Vec<String> },
}

/// Subtitle line printed under the header (difficulty, size, seed, ...).
pub struct PuzzleMeta {
    pub subtitle: String,
}

/// Static description + generator + renderer for one puzzle type.
pub trait PuzzleDef: Send + Sync {
    fn kind(&self) -> PuzzleKind;
    fn label(&self) -> &'static str;
    fn category(&self) -> &'static str;
    fn blurb(&self) -> &'static str;
    /// Selectable grid sizes; `default_size` is `sizes()[0]`.
    fn sizes(&self) -> &'static [usize];
    fn default_size(&self) -> usize {
        self.sizes()[0]
    }
    /// When `Some((min, max))`, the size option is shown as a free numeric
    /// height textbox clamped to `[min, max]` instead of a combo box
    /// (Suguru: width is fixed, height is entered manually).
    fn height_input(&self) -> Option<(usize, usize)> {
        None
    }
    /// Selectable difficulty labels (empty = no difficulty setting).
    fn difficulties(&self) -> &'static [&'static str];
    fn generate(&self, size: usize, difficulty: u8, seed: u64) -> PuzzleDoc;
    /// Generate with optional user-supplied words (used by the word search).
    /// Default implementation ignores `custom_words`.
    fn generate_with(&self, size: usize, difficulty: u8, seed: u64, custom_words: &str) -> PuzzleDoc {
        let _ = custom_words;
        self.generate(size, difficulty, seed)
    }
    fn meta(&self, doc: &PuzzleDoc) -> PuzzleMeta;
    fn render(&self, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender;
    /// Dutch rule lines, optionally printed together with the puzzle.
    fn rules(&self) -> &'static [&'static str];
    /// Small thumbnail PNG for the visual picker (fixed seed, cached).
    fn preview_png(&self) -> Vec<u8>;
}

pub struct SudokuDef;
impl PuzzleDef for SudokuDef {
    fn kind(&self) -> PuzzleKind {
        PuzzleKind::Sudoku
    }
    fn label(&self) -> &'static str {
        "Sudoku"
    }
    fn category(&self) -> &'static str {
        "Raster"
    }
    fn blurb(&self) -> &'static str {
        PuzzleKind::Sudoku.blurb()
    }
    fn sizes(&self) -> &'static [usize] {
        &[9]
    }
    fn difficulties(&self) -> &'static [&'static str] {
        &["Makkelijk", "Gemiddeld", "Moeilijk", "Expert"]
    }
    fn generate(&self, _size: usize, difficulty: u8, seed: u64) -> PuzzleDoc {
        let d = SudokuDifficulty::ALL[(difficulty as usize) % SudokuDifficulty::ALL.len()];
        PuzzleDoc::Sudoku(sudoku::generate_sudoku_cached(d, seed))
    }
    fn meta(&self, doc: &PuzzleDoc) -> PuzzleMeta {
        if let PuzzleDoc::Sudoku(p) = doc {
            PuzzleMeta {
                subtitle: format!(
                    "{} | {} cijfers | #{}",
                    p.difficulty.label_nl(),
                    p.clue_count,
                    p.seed % 1_000_000
                ),
            }
        } else {
            unreachable!()
        }
    }
    fn render(&self, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender {
        if let PuzzleDoc::Sudoku(p) = doc {
            let grid = if show_solution { &p.solution } else { &p.puzzle };
            let png = sudoku::render_sudoku_png(grid, 19);
            let width_dots = 189;
            let solution = if show_solution {
                None
            } else {
                Some((sudoku::render_sudoku_png(&p.solution, 19), 189))
            };
            PuzzleRender::Bitmap {
                png,
                width_dots,
                solution,
            }
        } else {
            unreachable!()
        }
    }
    fn rules(&self) -> &'static [&'static str] {
        &[
            "Vul elke rij, kolom en 3x3-vak met de cijfers 1 t/m 9.",
            "Elk cijfer komt precies één keer voor in elke rij, kolom en vak.",
        ]
    }
    fn preview_png(&self) -> Vec<u8> {
        let p = sudoku::generate_sudoku_cached(SudokuDifficulty::Medium, 424_242);
        sudoku::render_sudoku_png(&p.puzzle, 13)
    }
}

pub struct SuguruDef;
impl PuzzleDef for SuguruDef {
    fn kind(&self) -> PuzzleKind {
        PuzzleKind::Suguru
    }
    fn label(&self) -> &'static str {
        "Suguru / Tectonic"
    }
    fn category(&self) -> &'static str {
        "Raster"
    }
    fn blurb(&self) -> &'static str {
        PuzzleKind::Suguru.blurb()
    }
    fn sizes(&self) -> &'static [usize] {
        &[24]
    }
    fn height_input(&self) -> Option<(usize, usize)> {
        Some((8, 512))
    }
    fn difficulties(&self) -> &'static [&'static str] {
        &["Makkelijk", "Gemiddeld", "Moeilijk"]
    }
    fn generate(&self, size: usize, difficulty: u8, seed: u64) -> PuzzleDoc {
        let d = SuguruDifficulty::ALL[(difficulty as usize) % SuguruDifficulty::ALL.len()];
        PuzzleDoc::Suguru(suguru::generate_suguru_cached(size, d, seed))
    }
    fn meta(&self, doc: &PuzzleDoc) -> PuzzleMeta {
        if let PuzzleDoc::Suguru(p) = doc {
            PuzzleMeta {
                subtitle: format!(
                    "{}x{} | {} | #{}",
                    p.size,
                    p.height,
                    p.difficulty.label_nl(),
                    p.seed % 1_000_000
                ),
            }
        } else {
            unreachable!()
        }
    }
    fn render(&self, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender {
        if let PuzzleDoc::Suguru(p) = doc {
            let cell_px = (182 / p.size as u32).clamp(22, 34);
            let sol_cell = (130 / p.size as u32).clamp(16, 24);
            let png = suguru::render_suguru_png(p, show_solution, cell_px);
            let width_dots = 192;
            let solution = if show_solution {
                None
            } else {
                Some((suguru::render_suguru_png(p, true, sol_cell), 140))
            };
            PuzzleRender::Bitmap {
                png,
                width_dots,
                solution,
            }
        } else {
            unreachable!()
        }
    }
    fn rules(&self) -> &'static [&'static str] {
        &[
            "Verdeel het rooster in groepen van 1 t/m 5 cellen.",
            "In elke groep staat elk cijfer 1 t/m groepsgrootte precies één keer.",
            "Gelijke cijfers mogen elkaar niet raken, ook niet schuin.",
        ]
    }
    fn preview_png(&self) -> Vec<u8> {
        let p = suguru::generate_suguru_cached(24, SuguruDifficulty::Medium, 424_242);
        suguru::render_suguru_png(&p, false, 13)
    }
}

pub struct NonogramDef;
impl PuzzleDef for NonogramDef {
    fn kind(&self) -> PuzzleKind {
        PuzzleKind::Nonogram
    }
    fn label(&self) -> &'static str {
        "Nonogram (Picross)"
    }
    fn category(&self) -> &'static str {
        "Afbeelding"
    }
    fn blurb(&self) -> &'static str {
        PuzzleKind::Nonogram.blurb()
    }
    fn sizes(&self) -> &'static [usize] {
        &[5, 8, 10]
    }
    fn difficulties(&self) -> &'static [&'static str] {
        &[]
    }
    fn generate(&self, size: usize, _difficulty: u8, seed: u64) -> PuzzleDoc {
        PuzzleDoc::Nonogram(nonogram::generate_nonogram_cached(size, seed))
    }
    fn meta(&self, doc: &PuzzleDoc) -> PuzzleMeta {
        if let PuzzleDoc::Nonogram(p) = doc {
            PuzzleMeta {
                subtitle: format!("{0}x{0} | #{1}", p.size, p.seed % 1_000_000),
            }
        } else {
            unreachable!()
        }
    }
    fn render(&self, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender {
        if let PuzzleDoc::Nonogram(p) = doc {
            let cell_px = if p.size <= 5 {
                20
            } else if p.size <= 8 {
                15
            } else {
                13
            };
            let png = nonogram::render_nonogram_png(p, show_solution, cell_px);
            let width_dots = 196;
            let solution = if show_solution {
                None
            } else {
                Some((nonogram::render_nonogram_png(p, true, 10), 150))
            };
            PuzzleRender::Bitmap {
                png,
                width_dots,
                solution,
            }
        } else {
            unreachable!()
        }
    }
    fn rules(&self) -> &'static [&'static str] {
        &[
            "Vul cellen in (zwart) volgens de cijfers bij rijen en kolommen.",
            "Een cijfer geeft het aantal aaneengesloten gevulde cellen.",
            "Meerdere cijfers = meerdere blokken, gescheiden door leeg.",
        ]
    }
    fn preview_png(&self) -> Vec<u8> {
        let p = nonogram::generate_nonogram_cached(8, 424_242);
        nonogram::render_nonogram_png(&p, false, 12)
    }
}

pub struct HitoriDef;
impl PuzzleDef for HitoriDef {
    fn kind(&self) -> PuzzleKind {
        PuzzleKind::Hitori
    }
    fn label(&self) -> &'static str {
        "Hitori"
    }
    fn category(&self) -> &'static str {
        "Getallen"
    }
    fn blurb(&self) -> &'static str {
        PuzzleKind::Hitori.blurb()
    }
    fn sizes(&self) -> &'static [usize] {
        &[7, 8, 9, 10]
    }
    fn difficulties(&self) -> &'static [&'static str] {
        &[]
    }
    fn generate(&self, size: usize, _difficulty: u8, seed: u64) -> PuzzleDoc {
        PuzzleDoc::Hitori(hitori::generate_hitori_cached(size, seed))
    }
    fn meta(&self, doc: &PuzzleDoc) -> PuzzleMeta {
        if let PuzzleDoc::Hitori(p) = doc {
            PuzzleMeta {
                subtitle: format!("{0}x{0} | #{1}", p.size, p.seed % 1_000_000),
            }
        } else {
            unreachable!()
        }
    }
    fn render(&self, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender {
        if let PuzzleDoc::Hitori(p) = doc {
            let cell_px = (200 / p.size as u32).clamp(18, 26);
            let png = hitori::render_hitori_png(p, show_solution, cell_px);
            let sol_cell = (140 / p.size as u32).clamp(12, 18);
            let solution = if show_solution {
                None
            } else {
                Some((hitori::render_hitori_png(p, true, sol_cell), 150))
            };
            PuzzleRender::Bitmap {
                png,
                width_dots: 210,
                solution,
            }
        } else {
            unreachable!()
        }
    }
    fn rules(&self) -> &'static [&'static str] {
        &[
            "Maak cellen zwart zodat geen cijfer vaker voorkomt in een rij of kolom.",
            "Zwarte cellen mogen niet (ook niet schuin) naast elkaar liggen.",
            "Alle witte cellen moeten met elkaar verbonden zijn.",
        ]
    }
    fn preview_png(&self) -> Vec<u8> {
        let p = hitori::generate_hitori_cached(8, 424_242);
        hitori::render_hitori_png(&p, false, 13)
    }
}

pub struct NurikabeDef;
impl PuzzleDef for NurikabeDef {
    fn kind(&self) -> PuzzleKind {
        PuzzleKind::Nurikabe
    }
    fn label(&self) -> &'static str {
        "Nurikabe"
    }
    fn category(&self) -> &'static str {
        "Schaduw"
    }
    fn blurb(&self) -> &'static str {
        PuzzleKind::Nurikabe.blurb()
    }
    fn sizes(&self) -> &'static [usize] {
        &[7, 8, 9, 10]
    }
    fn difficulties(&self) -> &'static [&'static str] {
        &[]
    }
    fn generate(&self, size: usize, _difficulty: u8, seed: u64) -> PuzzleDoc {
        PuzzleDoc::Nurikabe(nurikabe::generate_nurikabe_cached(size, seed))
    }
    fn meta(&self, doc: &PuzzleDoc) -> PuzzleMeta {
        if let PuzzleDoc::Nurikabe(p) = doc {
            PuzzleMeta {
                subtitle: format!("{0}x{0} | #{1}", p.size, p.seed % 1_000_000),
            }
        } else {
            unreachable!()
        }
    }
    fn render(&self, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender {
        if let PuzzleDoc::Nurikabe(p) = doc {
            let cell_px = (200 / p.size as u32).clamp(18, 26);
            let png = nurikabe::render_nurikabe_png(p, show_solution, cell_px);
            let sol_cell = (140 / p.size as u32).clamp(12, 18);
            let solution = if show_solution {
                None
            } else {
                Some((nurikabe::render_nurikabe_png(p, true, sol_cell), 150))
            };
            PuzzleRender::Bitmap {
                png,
                width_dots: 210,
                solution,
            }
        } else {
            unreachable!()
        }
    }
    fn rules(&self) -> &'static [&'static str] {
        &[
            "Elk wit eiland bevat precies één cijfer: de grootte van het eiland.",
            "De zwarte zee moet overal met elkaar verbonden zijn.",
            "Er mag geen 2x2 vlak volledig zwart zijn.",
        ]
    }
    fn preview_png(&self) -> Vec<u8> {
        let p = nurikabe::generate_nurikabe_cached(8, 424_242);
        nurikabe::render_nurikabe_png(&p, true, 13)
    }
}

pub struct ShikakuDef;
impl PuzzleDef for ShikakuDef {
    fn kind(&self) -> PuzzleKind {
        PuzzleKind::Shikaku
    }
    fn label(&self) -> &'static str {
        "Shikaku"
    }
    fn category(&self) -> &'static str {
        "Vakken"
    }
    fn blurb(&self) -> &'static str {
        PuzzleKind::Shikaku.blurb()
    }
    fn sizes(&self) -> &'static [usize] {
        &[7, 8, 9, 10]
    }
    fn difficulties(&self) -> &'static [&'static str] {
        &[]
    }
    fn generate(&self, size: usize, _difficulty: u8, seed: u64) -> PuzzleDoc {
        PuzzleDoc::Shikaku(shikaku::generate_shikaku_cached(size, seed))
    }
    fn meta(&self, doc: &PuzzleDoc) -> PuzzleMeta {
        if let PuzzleDoc::Shikaku(p) = doc {
            PuzzleMeta {
                subtitle: format!("{0}x{0} | {1} vakken | #{2}", p.size, p.rects.len(), p.seed % 1_000_000),
            }
        } else {
            unreachable!()
        }
    }
    fn render(&self, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender {
        if let PuzzleDoc::Shikaku(p) = doc {
            let cell_px = (200 / p.size as u32).clamp(18, 26);
            let png = shikaku::render_shikaku_png(p, show_solution, cell_px);
            let sol_cell = (140 / p.size as u32).clamp(12, 18);
            let solution = if show_solution {
                None
            } else {
                Some((shikaku::render_shikaku_png(p, true, sol_cell), 150))
            };
            PuzzleRender::Bitmap {
                png,
                width_dots: 210,
                solution,
            }
        } else {
            unreachable!()
        }
    }
    fn rules(&self) -> &'static [&'static str] {
        &[
            "Verdeel het rooster in rechthoeken.",
            "Elke rechthoek bevat precies één cijfer: zijn oppervlakte in cellen.",
        ]
    }
    fn preview_png(&self) -> Vec<u8> {
        let p = shikaku::generate_shikaku_cached(8, 424_242);
        shikaku::render_shikaku_png(&p, true, 13)
    }
}

pub struct WordSearchDef;
impl PuzzleDef for WordSearchDef {
    fn kind(&self) -> PuzzleKind {
        PuzzleKind::WordSearch
    }
    fn label(&self) -> &'static str {
        "Woordzoeker"
    }
    fn category(&self) -> &'static str {
        "Woord"
    }
    fn blurb(&self) -> &'static str {
        PuzzleKind::WordSearch.blurb()
    }
    fn sizes(&self) -> &'static [usize] {
        &[10, 12, 14]
    }
    fn difficulties(&self) -> &'static [&'static str] {
        &[]
    }
    fn generate(&self, size: usize, _difficulty: u8, seed: u64) -> PuzzleDoc {
        PuzzleDoc::WordSearch(wordsearch::generate_wordsearch_cached(size, seed))
    }
    fn generate_with(&self, size: usize, _difficulty: u8, seed: u64, custom_words: &str) -> PuzzleDoc {
        PuzzleDoc::WordSearch(wordsearch::generate_wordsearch_with_cached(size, seed, custom_words))
    }
    fn meta(&self, doc: &PuzzleDoc) -> PuzzleMeta {
        if let PuzzleDoc::WordSearch(p) = doc {
            PuzzleMeta {
                subtitle: format!("{0}x{0} | {1} woorden | #{2}", p.size, p.words.len(), p.seed % 1_000_000),
            }
        } else {
            unreachable!()
        }
    }
    fn render(&self, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender {
        if let PuzzleDoc::WordSearch(p) = doc {
            PuzzleRender::Text {
                lines: wordsearch::render_wordsearch_lines(p, show_solution),
            }
        } else {
            unreachable!()
        }
    }
    fn rules(&self) -> &'static [&'static str] {
        &[
            "Zoek alle woorden uit de lijst in het letterrooster.",
            "Woorden lopen horizontaal, verticaal of diagonaal, in beide richtingen.",
        ]
    }
    fn preview_png(&self) -> Vec<u8> {
        let p = wordsearch::generate_wordsearch_cached(10, 424_242);
        wordsearch::render_wordsearch_png(&p, 11)
    }
}

pub struct BingoDef;
impl PuzzleDef for BingoDef {
    fn kind(&self) -> PuzzleKind {
        PuzzleKind::Bingo
    }
    fn label(&self) -> &'static str {
        "Bingo"
    }
    fn category(&self) -> &'static str {
        "Tekst"
    }
    fn blurb(&self) -> &'static str {
        PuzzleKind::Bingo.blurb()
    }
    fn sizes(&self) -> &'static [usize] {
        &[5]
    }
    fn difficulties(&self) -> &'static [&'static str] {
        &[]
    }
    fn generate(&self, _size: usize, _difficulty: u8, seed: u64) -> PuzzleDoc {
        PuzzleDoc::Bingo(bingo::generate_bingo_cached(5, seed))
    }
    fn meta(&self, doc: &PuzzleDoc) -> PuzzleMeta {
        if let PuzzleDoc::Bingo(p) = doc {
            PuzzleMeta {
                subtitle: format!("{0}x{0} | #{1}", p.size, p.seed % 1_000_000),
            }
        } else {
            unreachable!()
        }
    }
    fn render(&self, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender {
        if let PuzzleDoc::Bingo(p) = doc {
            PuzzleRender::Text {
                lines: bingo::render_bingo_lines(p, show_solution),
            }
        } else {
            unreachable!()
        }
    }
    fn rules(&self) -> &'static [&'static str] {
        &[
            "Streep een getal af zodra het wordt getrokken.",
            "Volle rij, kolom of diagonaal = bingo!",
        ]
    }
    fn preview_png(&self) -> Vec<u8> {
        let p = bingo::generate_bingo_cached(5, 424_242);
        bingo::render_bingo_png(&p, 13)
    }
}

/// All registered puzzles, in picker order.
pub static DEFS: &[&dyn PuzzleDef] = &[
    &SudokuDef as &dyn PuzzleDef,
    &SuguruDef as &dyn PuzzleDef,
    &NonogramDef as &dyn PuzzleDef,
    &HitoriDef as &dyn PuzzleDef,
    &NurikabeDef as &dyn PuzzleDef,
    &ShikakuDef as &dyn PuzzleDef,
    &WordSearchDef as &dyn PuzzleDef,
    &BingoDef as &dyn PuzzleDef,
];

pub fn def_for(kind: PuzzleKind) -> &'static dyn PuzzleDef {
    DEFS.iter()
        .find(|d| d.kind() == kind)
        .copied()
        .expect("unknown puzzle kind")
}

pub fn generate(kind: PuzzleKind, size: usize, difficulty: u8, seed: u64) -> PuzzleDoc {
    def_for(kind).generate(size, difficulty, seed)
}

pub fn generate_with(
    kind: PuzzleKind,
    size: usize,
    difficulty: u8,
    seed: u64,
    custom_words: &str,
) -> PuzzleDoc {
    def_for(kind).generate_with(size, difficulty, seed, custom_words)
}

pub fn render(kind: PuzzleKind, doc: &PuzzleDoc, show_solution: bool) -> PuzzleRender {
    def_for(kind).render(doc, show_solution)
}

pub fn meta(kind: PuzzleKind, doc: &PuzzleDoc) -> PuzzleMeta {
    def_for(kind).meta(doc)
}

/// Cached preview thumbnail per kind (fixed seed so the picker is stable).
pub fn preview_png(kind: PuzzleKind) -> Vec<u8> {
    static CACHE: OnceLock<Mutex<HashMap<PuzzleKind, Vec<u8>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(png) = guard.get(&kind) {
            return png.clone();
        }
    }
    let png = def_for(kind).preview_png();
    if let Ok(mut guard) = cache.lock() {
        guard.insert(kind, png.clone());
    }
    png
}
