use base64::Engine;
use image::DynamicImage;
use serde::{Deserialize, Serialize};

use super::profile::LineSpacing;
use crate::protocol::commands::FontKind;
use crate::protocol::custom_chars::CustomGlyphBank;
use crate::protocol::graphics::{DitherAlgorithm, GraphicsDensity, ImageProcessOptions};
use crate::protocol::math::MathSyntax;
use crate::puzzles::registry::PuzzleKind;
use crate::puzzles::sudoku::{SudokuDifficulty, next_random_seed};
use crate::puzzles::suguru::SuguruDifficulty;

pub const DOCUMENT_SCHEMA_VERSION: u32 = 1;

/// Horizontal alignment for text and images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Left => "Links",
            Self::Center => "Gecentreerd",
            Self::Right => "Rechts",
        }
    }
}

/// Character-level style flags supported by the Star SP300.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TextStyle {
    pub double_width: bool,
    pub double_height: bool,
    pub emphasized: bool,
    pub underline: bool,
    pub upperline: bool,
    pub highlighted: bool,
    pub use_custom_charset: bool,
}

/// A styled text block (supports multi-line text with line-level font & inversion).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextBlock {
    pub text: String,
    pub font: FontKind,
    /// Inverted (upside-down) printing `<SI>` — valid only at start of line.
    pub inverted: bool,
    pub align: TextAlign,
    pub style: TextStyle,
}

impl Default for TextBlock {
    fn default() -> Self {
        Self {
            text: "Nieuwe tekst".into(),
            font: FontKind::Font7x9HalfDot,
            inverted: false,
            align: TextAlign::Left,
            style: TextStyle::default(),
        }
    }
}

/// Horizontal divider line styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DividerStyle {
    #[default]
    Dashed,
    Double,
    Stars,
    Dots,
    SolidLine,
    BlockBar,
}

impl DividerStyle {
    pub const ALL: [DividerStyle; 6] = [
        Self::Dashed,
        Self::Double,
        Self::Stars,
        Self::Dots,
        Self::SolidLine,
        Self::BlockBar,
    ];

    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Dashed => "Streepjes (---)",
            Self::Double => "Dubbele lijn (===)",
            Self::Stars => "Sterretjes (***)",
            Self::Dots => "Stippen (...)",
            Self::SolidLine => "Doorlopende lijn (───)",
            Self::BlockBar => "Blokbalk (■■■)",
        }
    }

    pub fn glyph_char(self) -> char {
        match self {
            Self::Dashed => '-',
            Self::Double => '=',
            Self::Stars => '*',
            Self::Dots => '.',
            Self::SolidLine => '─',
            Self::BlockBar => '■',
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DividerBlock {
    pub style: DividerStyle,
    pub emphasized: bool,
}

impl Default for DividerBlock {
    fn default() -> Self {
        Self {
            style: DividerStyle::Dashed,
            emphasized: false,
        }
    }
}

/// Two-column key/value row (e.g. receipt item + price, left-aligned and right-aligned).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyValueBlock {
    pub left: String,
    pub right: String,
    pub fill_char: char,
    pub font: FontKind,
    pub emphasized: bool,
    #[serde(default)]
    pub use_custom_charset: bool,
}

impl Default for KeyValueBlock {
    fn default() -> Self {
        Self {
            left: "Artikel".into(),
            right: "EUR 4,50".into(),
            fill_char: ' ',
            font: FontKind::Font7x9HalfDot,
            emphasized: false,
            use_custom_charset: false,
        }
    }
}

/// Printer hardware / layout action block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrinterAction {
    Buzzer,
    AutoCut { partial: bool },
    CashDrawer1,
    CashDrawer2,
    FormFeed,
}

impl PrinterAction {
    pub fn label_nl(&self) -> &'static str {
        match self {
            Self::Buzzer => "Zoemer / pieptoon (<RS>)",
            Self::AutoCut { partial: true } => "Papier gedeeltelijk snijden (ESC d 1)",
            Self::AutoCut { partial: false } => "Papier volledig snijden (ESC d 0)",
            Self::CashDrawer1 => "Kassalade 1 openen (<BEL>)",
            Self::CashDrawer2 => "Kassalade 2 openen (<SUB>)",
            Self::FormFeed => "Paginadoorvoer (<FF>)",
        }
    }
}

/// Embedded image block (stored as base64 PNG/source bytes for portable `.bon.json` files).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageBlock {
    pub name: String,
    /// Base64-encoded image bytes (PNG/JPEG/BMP/etc.).
    pub image_base64: String,
    pub options: ImageProcessOptions,
}

impl ImageBlock {
    pub fn from_bytes(name: impl Into<String>, raw_bytes: &[u8]) -> Result<Self, String> {
        // Validate decodability immediately
        image::load_from_memory(raw_bytes).map_err(|e| format!("Ongeldige afbeelding: {e}"))?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(raw_bytes);
        Ok(Self {
            name: name.into(),
            image_base64: b64,
            options: ImageProcessOptions::default(),
        })
    }

    pub fn decode_image(&self) -> Result<DynamicImage, String> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&self.image_base64)
            .map_err(|e| format!("Base64-fout: {e}"))?;
        image::load_from_memory(&bytes).map_err(|e| format!("Afbeelding laden mislukt: {e}"))
    }
}

/// Math formula block rendered via LaTeX or Typst into dot-matrix graphics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MathBlock {
    pub syntax: MathSyntax,
    pub formula: String,
    pub display_mode: bool,
    pub dpi: u32,
    /// When true, uses the natural rendered pixel width capped at the printer's max width.
    pub auto_width: bool,
    pub image_options: ImageProcessOptions,
}

impl MathBlock {
    pub fn with_syntax(syntax: MathSyntax) -> Self {
        Self {
            syntax,
            formula: syntax.default_formula().into(),
            display_mode: true,
            dpi: 180,
            auto_width: true,
            image_options: ImageProcessOptions {
                density: GraphicsDensity::Single,
                dither: DitherAlgorithm::Threshold,
                width_dots: 190,
                brightness: 0,
                contrast: 20,
                threshold: 185,
                invert: false,
                align: TextAlign::Center,
                unidirectional: true,
            },
        }
    }
}

impl Default for MathBlock {
    fn default() -> Self {
        Self::with_syntax(MathSyntax::Typst)
    }
}

/// Sudoku puzzle block embedded directly in a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SudokuBlock {
    pub title: String,
    /// Print header title and difficulty/seed text above the Sudoku grid (default: false = grid only).
    #[serde(default)]
    pub show_header_text: bool,
    pub difficulty: SudokuDifficulty,
    pub include_solution: bool,
    /// Hide the puzzle grid in the on-screen preview so the user can't peek before printing.
    pub hide_in_preview: bool,
    /// When true, keep the exact same seed after printing instead of auto-regenerating.
    pub fixed_seed: bool,
    pub seed: u64,
}

impl Default for SudokuBlock {
    fn default() -> Self {
        Self {
            title: "SUDOKU".into(),
            show_header_text: false,
            difficulty: SudokuDifficulty::Medium,
            include_solution: false,
            hide_in_preview: false,
            fixed_seed: false,
            seed: next_random_seed(1),
        }
    }
}

impl SudokuBlock {
    pub fn regenerate(&mut self) {
        self.seed = next_random_seed(self.seed.wrapping_add(1));
    }
}

/// Suguru (Tectonic) Nikoli puzzle block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuguruBlock {
    pub title: String,
    #[serde(default)]
    pub show_header_text: bool,
    pub size: usize,
    pub difficulty: SuguruDifficulty,
    pub include_solution: bool,
    pub hide_in_preview: bool,
    pub fixed_seed: bool,
    pub seed: u64,
}

impl Default for SuguruBlock {
    fn default() -> Self {
        Self {
            title: "SUGURU".into(),
            show_header_text: false,
            size: 6,
            difficulty: SuguruDifficulty::Medium,
            include_solution: false,
            hide_in_preview: false,
            fixed_seed: false,
            seed: next_random_seed(2),
        }
    }
}

impl SuguruBlock {
    pub fn regenerate(&mut self) {
        self.seed = next_random_seed(self.seed.wrapping_add(1));
    }
}

/// Nonogram (Picross) Nikoli puzzle block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonogramBlock {
    pub title: String,
    #[serde(default)]
    pub show_header_text: bool,
    pub size: usize,
    pub include_solution: bool,
    pub hide_in_preview: bool,
    pub fixed_seed: bool,
    pub seed: u64,
}

impl Default for NonogramBlock {
    fn default() -> Self {
        Self {
            title: "NONOGRAM".into(),
            show_header_text: false,
            size: 8,
            include_solution: false,
            hide_in_preview: false,
            fixed_seed: false,
            seed: next_random_seed(3),
        }
    }
}

impl NonogramBlock {
    pub fn regenerate(&mut self) {
        self.seed = next_random_seed(self.seed.wrapping_add(1));
    }
}

/// One unified puzzle block: pick any registered puzzle via `kind`.
/// Replaces the old per-puzzle block types (Sudoku/Suguru/Nonogram), which are
/// migrated into this block on load (`Document::normalize_puzzles`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PuzzleBlock {
    pub kind: PuzzleKind,
    /// Print header title and meta line above the puzzle (default: false = puzzle only).
    #[serde(default)]
    pub show_header_text: bool,
    /// Grid size; 0 means the puzzle's default size.
    #[serde(default)]
    pub size: usize,
    /// Index into the puzzle's difficulty list.
    #[serde(default = "default_difficulty")]
    pub difficulty: u8,
    #[serde(default)]
    pub include_solution: bool,
    /// Print the puzzle's rules together with the puzzle itself.
    #[serde(default)]
    pub print_rules: bool,
    /// Optional user-supplied words (used by the word search; empty = default pool).
    #[serde(default)]
    pub custom_words: String,
    /// Hide the puzzle in the on-screen preview so the user can't peek before printing.
    #[serde(default)]
    pub hide_in_preview: bool,
    /// When true, keep the exact same seed after printing instead of auto-regenerating.
    #[serde(default)]
    pub fixed_seed: bool,
    pub seed: u64,
}

fn default_difficulty() -> u8 {
    1
}

impl Default for PuzzleBlock {
    fn default() -> Self {
        Self {
            kind: PuzzleKind::Sudoku,
            show_header_text: false,
            size: 0,
            difficulty: default_difficulty(),
            include_solution: false,
            print_rules: false,
            custom_words: String::new(),
            hide_in_preview: false,
            fixed_seed: false,
            seed: next_random_seed(10),
        }
    }
}

impl PuzzleBlock {
    pub fn effective_size(&self) -> usize {
        let def = crate::puzzles::registry::def_for(self.kind);
        if self.size == 0 {
            def.default_size()
        } else {
            self.size
        }
    }

    pub fn regenerate(&mut self) {
        self.seed = next_random_seed(self.seed.wrapping_add(1));
    }
}

impl From<&SudokuBlock> for PuzzleBlock {
    fn from(sb: &SudokuBlock) -> Self {
        let difficulty = SudokuDifficulty::ALL
            .iter()
            .position(|d| *d == sb.difficulty)
            .unwrap_or(1) as u8;
        Self {
            kind: PuzzleKind::Sudoku,
            show_header_text: sb.show_header_text,
            size: 9,
            difficulty,
            include_solution: sb.include_solution,
            print_rules: false,
            custom_words: String::new(),
            hide_in_preview: sb.hide_in_preview,
            fixed_seed: sb.fixed_seed,
            seed: sb.seed,
        }
    }
}

impl From<&SuguruBlock> for PuzzleBlock {
    fn from(sg: &SuguruBlock) -> Self {
        let difficulty = SuguruDifficulty::ALL
            .iter()
            .position(|d| *d == sg.difficulty)
            .unwrap_or(1) as u8;
        Self {
            kind: PuzzleKind::Suguru,
            show_header_text: sg.show_header_text,
            size: sg.size,
            difficulty,
            include_solution: sg.include_solution,
            print_rules: false,
            custom_words: String::new(),
            hide_in_preview: sg.hide_in_preview,
            fixed_seed: sg.fixed_seed,
            seed: sg.seed,
        }
    }
}

impl From<&NonogramBlock> for PuzzleBlock {
    fn from(ng: &NonogramBlock) -> Self {
        Self {
            kind: PuzzleKind::Nonogram,
            show_header_text: ng.show_header_text,
            size: ng.size,
            difficulty: 0,
            include_solution: ng.include_solution,
            print_rules: false,
            custom_words: String::new(),
            hide_in_preview: ng.hide_in_preview,
            fixed_seed: ng.fixed_seed,
            seed: ng.seed,
        }
    }
}

/// Imported or inline Markdown / plain text block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkdownBlock {
    pub name: String,
    pub source: String,
    pub font: FontKind,
}

impl Default for MarkdownBlock {
    fn default() -> Self {
        Self {
            name: "notitie.md".into(),
            source: "# Koptekst\n\nDit is **vet**, *cursief* en `code`.\n\n- Punt 1\n- Punt 2".into(),
            font: FontKind::Font7x9HalfDot,
        }
    }
}

/// Fetched Wikipedia article block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikipediaBlock {
    pub lang: String,
    pub query: String,
    pub summary_only: bool,
    pub max_paragraphs: usize,
    #[serde(default)]
    pub unlimited_paragraphs: bool,
    pub font: FontKind,
    pub include_source_footer: bool,
    pub fetched_title: String,
    pub fetched_markdown: String,
    pub fetched_url: String,
    #[serde(skip)]
    pub last_error: Option<String>,
}

impl Default for WikipediaBlock {
    fn default() -> Self {
        Self {
            lang: "nl".into(),
            query: "Matrixprinter".into(),
            summary_only: true,
            max_paragraphs: 4,
            unlimited_paragraphs: false,
            font: FontKind::Font5x9TwoPulse,
            include_source_footer: true,
            fetched_title: String::new(),
            fetched_markdown: String::new(),
            fetched_url: String::new(),
            last_error: None,
        }
    }
}

/// Extensible document block enum.
/// New features (e.g. Barcode, QR, Table, more Puzzles) plug in cleanly as new variants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DocumentBlock {
    Text(TextBlock),
    KeyValue(KeyValueBlock),
    Markdown(MarkdownBlock),
    Wikipedia(WikipediaBlock),
    Image(ImageBlock),
    Math(MathBlock),
    /// Unified puzzle block (all puzzles selectable via `PuzzleBlock::kind`).
    Puzzle(PuzzleBlock),
    /// Legacy puzzle blocks (kept only so old .bon.json files still load;
    /// converted to `Puzzle` by `Document::normalize_puzzles`).
    Sudoku(SudokuBlock),
    Suguru(SuguruBlock),
    Nonogram(NonogramBlock),
    Divider(DividerBlock),
    Feed { lines: u8 },
    LineSpacing { spacing: LineSpacing },
    Margins { left: u8, right: u8 },
    Action { action: PrinterAction },
}

impl DocumentBlock {
    pub fn title_nl(&self) -> &'static str {
        match self {
            Self::Text(_) => "Tekst",
            Self::KeyValue(_) => "Artikel / Regel (L+R)",
            Self::Markdown(_) => "Markdown / TXT",
            Self::Wikipedia(_) => "Wikipedia-artikel",
            Self::Image(_) => "Afbeelding",
            Self::Math(_) => "Wiskundeformule",
            Self::Puzzle(_) => "Puzzel",
            Self::Sudoku(_) => "Puzzel: Sudoku",
            Self::Suguru(_) => "Puzzel: Suguru",
            Self::Nonogram(_) => "Puzzel: Nonogram",
            Self::Divider(_) => "Scheidingslijn",
            Self::Feed { .. } => "Witruimte (regels)",
            Self::LineSpacing { .. } => "Regelafstand",
            Self::Margins { .. } => "Marges",
            Self::Action { .. } => "Printeractie",
        }
    }
}

/// Top-level serializable document saved as `.bon.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub version: u32,
    pub title: String,
    pub blocks: Vec<DocumentBlock>,
    #[serde(default)]
    pub custom_chars: CustomGlyphBank,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            version: DOCUMENT_SCHEMA_VERSION,
            title: "Nieuwe bon".into(),
            blocks: vec![DocumentBlock::Text(TextBlock {
                text: "WELKOM!".into(),
                align: TextAlign::Center,
                style: TextStyle {
                    double_width: true,
                    emphasized: true,
                    ..Default::default()
                },
                ..Default::default()
            })],
            custom_chars: CustomGlyphBank::with_examples(),
        }
    }
}

impl Document {
    /// Create a completely empty document with no blocks.
    pub fn empty() -> Self {
        Self {
            version: DOCUMENT_SCHEMA_VERSION,
            title: "Nieuw document".into(),
            blocks: Vec::new(),
            custom_chars: CustomGlyphBank::with_examples(),
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let mut doc: Self = serde_json::from_str(json)?;
        doc.normalize_puzzles();
        Ok(doc)
    }

    /// Convert legacy per-puzzle blocks (Sudoku/Suguru/Nonogram) into the
    /// unified `Puzzle` block, so old .bon.json files keep working.
    pub fn normalize_puzzles(&mut self) {
        for block in &mut self.blocks {
            match block {
                DocumentBlock::Sudoku(sb) => {
                    let pb = PuzzleBlock::from(&*sb);
                    *block = DocumentBlock::Puzzle(pb);
                }
                DocumentBlock::Suguru(sg) => {
                    let pb = PuzzleBlock::from(&*sg);
                    *block = DocumentBlock::Puzzle(pb);
                }
                DocumentBlock::Nonogram(ng) => {
                    let pb = PuzzleBlock::from(&*ng);
                    *block = DocumentBlock::Puzzle(pb);
                }
                _ => {}
            }
        }
    }
}
