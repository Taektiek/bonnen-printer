use serde::{Deserialize, Serialize};

use crate::protocol::codepage::CodePage;
use crate::protocol::commands::{FontKind, InternationalCharset};
use crate::protocol::math::MathSyntax;

/// Paper feed mechanism type (Manual p. 37).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FeedMechanism {
    #[default]
    Friction,
    Sprocket,
}

impl FeedMechanism {
    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Friction => "Frictie-invoer (bonrol)",
            Self::Sprocket => "Tractor-invoer (kettingpapier)",
        }
    }
}

/// Configurable line spacing presets supported by Star SP300.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LineSpacing {
    /// 1/6 inch (`ESC z 1`, standard text)
    #[default]
    OneSixth,
    /// 1/8 inch (`ESC 0`, compact text)
    OneEighth,
    /// 1/12 inch (`ESC z 0`, tight spacing)
    OneTwelfth,
    /// 7/72 inch (`ESC 1`)
    SevenSeventySeconds,
    /// Custom `n/72` inch (`ESC A n` + `ESC 2`, 0..=85)
    CustomN72(u8),
}

impl LineSpacing {
    pub fn label_nl(self) -> String {
        match self {
            Self::OneSixth => "1/6 inch (Standaard)".into(),
            Self::OneEighth => "1/8 inch (Compact)".into(),
            Self::OneTwelfth => "1/12 inch (Krap)".into(),
            Self::SevenSeventySeconds => "7/72 inch".into(),
            Self::CustomN72(n) => format!("{n}/72 inch (Aangepast)"),
        }
    }

    /// Vertical advance in 1/72-inch units (dots).
    pub fn dots_72(self) -> u8 {
        match self {
            Self::OneSixth => 12,
            Self::OneEighth => 9,
            Self::OneTwelfth => 6,
            Self::SevenSeventySeconds => 7,
            Self::CustomN72(n) => n.min(85),
        }
    }
}

/// Configurable hardware profile & DIP switch settings for the Star SP300.
/// All options can be changed anytime in the GUI as the user discovers their exact printer setup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrinterProfile {
    pub name: String,
    pub codepage: CodePage,
    pub international_charset: InternationalCharset,
    /// Base number of printable columns in 7x9 half-dot mode (typically 33 or 35 on 76mm paper).
    pub columns_7x9: usize,
    pub feed_mechanism: FeedMechanism,
    pub has_auto_cutter: bool,
    pub has_validation: bool,
    pub has_cash_drawer: bool,
    pub unidirectional_for_graphics: bool,
    pub default_line_spacing: LineSpacing,
    /// Default syntax for newly added math formula blocks (Typst by default).
    #[serde(default)]
    pub default_math_syntax: MathSyntax,
    /// Number of blank lines to feed at the end of a print job so the receipt clears the tear bar.
    pub end_feed_lines: u8,
}

impl Default for PrinterProfile {
    fn default() -> Self {
        Self {
            name: "Star SP300 (Standaard)".into(),
            codepage: CodePage::UsaEurope,
            international_charset: InternationalCharset::Usa,
            columns_7x9: 35,
            feed_mechanism: FeedMechanism::Friction,
            has_auto_cutter: false,
            has_validation: false,
            has_cash_drawer: false,
            unidirectional_for_graphics: true,
            default_line_spacing: LineSpacing::OneSixth,
            default_math_syntax: MathSyntax::Typst,
            end_feed_lines: 4,
        }
    }
}

impl PrinterProfile {
    pub fn max_columns_for_font(&self, font: FontKind) -> usize {
        font.max_columns(self.columns_7x9)
    }
}
