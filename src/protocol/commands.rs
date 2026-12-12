use serde::{Deserialize, Serialize};

/// Character font modes supported by the Star SP300 series.
/// Note: Font selection is valid only at the beginning of a line (Manual p. 33).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FontKind {
    /// 7x9 half-dot font (`ESC M`, power-on default).
    #[default]
    Font7x9HalfDot,
    /// 5x9 (2 pulses = 1 dot) font (`ESC P`).
    Font5x9TwoPulse,
    /// 5x9 (3 pulses = 1 dot) font (`ESC :`, not supported on SP311F/SP341F/SP321S).
    Font5x9ThreePulse,
}

impl FontKind {
    pub fn label_nl(self) -> &'static str {
        match self {
            FontKind::Font7x9HalfDot => "7×9 (half-dot, standaard)",
            FontKind::Font5x9TwoPulse => "5×9 (2 pulsen, smal)",
            FontKind::Font5x9ThreePulse => "5×9 (3 pulsen, breed)",
        }
    }

    /// Number of dot-columns per character cell (including inter-character spacing).
    pub fn cell_half_dots(self) -> usize {
        match self {
            FontKind::Font7x9HalfDot => 12,
            FontKind::Font5x9TwoPulse => 10,
            FontKind::Font5x9ThreePulse => 12,
        }
    }

    /// Approximate maximum columns on standard 400 half-dot (200 full-dot) printhead.
    pub fn max_columns(self, base_columns_7x9: usize) -> usize {
        match self {
            FontKind::Font7x9HalfDot => base_columns_7x9,
            FontKind::Font5x9TwoPulse => (base_columns_7x9 * 42 / 33).max(base_columns_7x9),
            FontKind::Font5x9ThreePulse => base_columns_7x9,
        }
    }
}

/// International character sets selectable via `ESC R n` (Manual p. 32, 63).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum InternationalCharset {
    #[default]
    Usa = 0x00,
    France = 0x01,
    Germany = 0x02,
    England = 0x03,
    Denmark = 0x04,
    Sweden = 0x05,
    Italy = 0x06,
    Spain = 0x07,
    Japan = 0x08,
}

impl InternationalCharset {
    pub const ALL: [InternationalCharset; 9] = [
        Self::Usa,
        Self::France,
        Self::Germany,
        Self::England,
        Self::Denmark,
        Self::Sweden,
        Self::Italy,
        Self::Spain,
        Self::Japan,
    ];

    pub fn from_code(n: u8) -> Option<Self> {
        match n {
            0 => Some(Self::Usa),
            1 => Some(Self::France),
            2 => Some(Self::Germany),
            3 => Some(Self::England),
            4 => Some(Self::Denmark),
            5 => Some(Self::Sweden),
            6 => Some(Self::Italy),
            7 => Some(Self::Spain),
            8 => Some(Self::Japan),
            _ => None,
        }
    }

    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Usa => "V.S. (Standaard)",
            Self::France => "Frankrijk",
            Self::Germany => "Duitsland",
            Self::England => "Engeland",
            Self::Denmark => "Denemarken",
            Self::Sweden => "Zweden",
            Self::Italy => "Italië",
            Self::Spain => "Spanje",
            Self::Japan => "Japan",
        }
    }
}

/// Downloadable character definition for `ESC & <0>` (Manual pp. 46-48).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadCharPayload {
    /// Pin alignment byte: `0x00` = pins 2..9 (pin 1 unused), `0x80` = pins 1..8 (pin 9 unused).
    pub m0: u8,
    /// Column bytes: 7 bytes for 7x9 (half-dot) font, or 5 bytes for 5x9 font.
    pub columns: Vec<u8>,
}

/// Strongly-typed Star SP300 control command stream element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sp300Command {
    // --- Character Setting (7-1) ---
    SelectInternational(InternationalCharset),
    SelectIbmCharset2,
    SelectIbmCharset1,
    SelectFont(FontKind),
    SetDoubleWidth(bool),
    SetDoubleHeight(bool),
    SetEmphasized(bool),
    SetUnderline(bool),
    SetUpperline(bool),
    SetHighlighted(bool),
    SetInverted(bool),

    // --- Line Spacing (7-2) ---
    LineFeed,
    CarriageReturn,
    SetLineSpacingOneSixth,
    SetLineSpacingOneEighth,
    FeedLines(u8),

    // --- Page Layout (7-3) ---
    FormFeed,
    SetPageLengthLines(u8),
    SetPageLengthInches(u8),
    SetVerticalTabs(Vec<u8>),
    VerticalTab,
    SetBottomMargin(u8),
    CancelBottomMargin,
    SetLeftMargin(u8),
    SetRightMargin(u8),
    SetHorizontalTabs(Vec<u8>),
    HorizontalTab,

    // --- Graphics Printing (7-4) ---
    SetLineSpacing7Of72,
    DefineLineSpacingN72(u8),
    ApplyDefinedLineSpacing,
    OneTimeFeedN72(u8),
    SetLineSpacingOneTwelfth,
    SetLineSpacingN216(u8),
    SetLineSpacingN144(u8),
    /// 8-dot single density bit image (`ESC K n1 00 m1..mn1`, 1..=200 bytes).
    BitImageSingleDensity(Vec<u8>),
    /// 8-dot double density bit image (`ESC L n1 n2 m1..mk`, 1..=400 bytes).
    BitImageDoubleDensity(Vec<u8>),

    // --- Download Characters (7-5) ---
    DefineDownloadChars {
        first: u8,
        last: u8,
        chars: Vec<DownloadCharPayload>,
    },
    SetDownloadCharsetEnabled(bool),

    // --- Peripheral Units (7-6) ---
    SetPeripheralPulse {
        on_tens_ms: u8,
        delay_tens_ms: u8,
    },
    DrivePeripheral1Deferred,
    DrivePeripheral1Immediate,
    DrivePeripheral2Immediate,

    // --- Other Control Codes (7-7) ---
    SoundBuzzer,
    CancelAndInit,
    SetUnidirectional(bool),
    Initialize,
    Enquiry,
    EnterStxEtx,
    TerminateStxEtx,
    AutoCut {
        partial: bool,
    },
    ValidationPrint(Vec<u8>),

    // --- Printable Data ---
    RawBytes(Vec<u8>),
}

impl Sp300Command {
    /// Encode this command into exact Star SP300 wire bytes.
    pub fn encode_into(&self, out: &mut Vec<u8>) {
        match self {
            Sp300Command::SelectInternational(cs) => {
                out.extend_from_slice(&[0x1B, 0x52, *cs as u8]);
            }
            Sp300Command::SelectIbmCharset2 => out.extend_from_slice(&[0x1B, 0x36]),
            Sp300Command::SelectIbmCharset1 => out.extend_from_slice(&[0x1B, 0x37]),
            Sp300Command::SelectFont(font) => match font {
                FontKind::Font7x9HalfDot => out.extend_from_slice(&[0x1B, 0x4D]),
                FontKind::Font5x9TwoPulse => out.extend_from_slice(&[0x1B, 0x50]),
                FontKind::Font5x9ThreePulse => out.extend_from_slice(&[0x1B, 0x3A]),
            },
            Sp300Command::SetDoubleWidth(on) => {
                out.extend_from_slice(&[0x1B, 0x57, if *on { 0x31 } else { 0x30 }]);
            }
            Sp300Command::SetDoubleHeight(on) => {
                out.extend_from_slice(&[0x1B, 0x68, if *on { 0x31 } else { 0x30 }]);
            }
            Sp300Command::SetEmphasized(on) => {
                out.extend_from_slice(&[0x1B, if *on { 0x45 } else { 0x46 }]);
            }
            Sp300Command::SetUnderline(on) => {
                out.extend_from_slice(&[0x1B, 0x2D, if *on { 0x31 } else { 0x30 }]);
            }
            Sp300Command::SetUpperline(on) => {
                out.extend_from_slice(&[0x1B, 0x5F, if *on { 0x31 } else { 0x30 }]);
            }
            Sp300Command::SetHighlighted(on) => {
                out.extend_from_slice(&[0x1B, if *on { 0x34 } else { 0x35 }]);
            }
            Sp300Command::SetInverted(on) => {
                out.push(if *on { 0x0F } else { 0x12 });
            }

            Sp300Command::LineFeed => out.push(0x0A),
            Sp300Command::CarriageReturn => out.push(0x0D),
            Sp300Command::SetLineSpacingOneSixth => out.extend_from_slice(&[0x1B, 0x7A, 0x31]),
            Sp300Command::SetLineSpacingOneEighth => out.extend_from_slice(&[0x1B, 0x30]),
            Sp300Command::FeedLines(n) => {
                let n = (*n).clamp(1, 127);
                out.extend_from_slice(&[0x1B, 0x61, n]);
            }

            Sp300Command::FormFeed => out.push(0x0C),
            Sp300Command::SetPageLengthLines(n) => {
                out.extend_from_slice(&[0x1B, 0x43, (*n).max(1)]);
            }
            Sp300Command::SetPageLengthInches(n) => {
                out.extend_from_slice(&[0x1B, 0x43, 0x00, (*n).clamp(1, 127)]);
            }
            Sp300Command::SetVerticalTabs(tabs) => {
                out.extend_from_slice(&[0x1B, 0x42]);
                let mut prev = 0u8;
                for &t in tabs.iter().take(16) {
                    if t > prev {
                        out.push(t);
                        prev = t;
                    }
                }
                out.push(0x00);
            }
            Sp300Command::VerticalTab => out.push(0x0B),
            Sp300Command::SetBottomMargin(n) => out.extend_from_slice(&[0x1B, 0x4E, *n]),
            Sp300Command::CancelBottomMargin => out.extend_from_slice(&[0x1B, 0x4F]),
            Sp300Command::SetLeftMargin(n) => out.extend_from_slice(&[0x1B, 0x6C, *n]),
            Sp300Command::SetRightMargin(n) => out.extend_from_slice(&[0x1B, 0x51, (*n).max(2)]),
            Sp300Command::SetHorizontalTabs(tabs) => {
                out.extend_from_slice(&[0x1B, 0x44]);
                let mut prev = 0u8;
                for &t in tabs.iter().take(16) {
                    if t > prev {
                        out.push(t);
                        prev = t;
                    }
                }
                out.push(0x00);
            }
            Sp300Command::HorizontalTab => out.push(0x09),

            Sp300Command::SetLineSpacing7Of72 => out.extend_from_slice(&[0x1B, 0x31]),
            Sp300Command::DefineLineSpacingN72(n) => {
                out.extend_from_slice(&[0x1B, 0x41, (*n).min(85)]);
            }
            Sp300Command::ApplyDefinedLineSpacing => out.extend_from_slice(&[0x1B, 0x32]),
            Sp300Command::OneTimeFeedN72(n) => {
                out.extend_from_slice(&[0x1B, 0x4A, (*n).max(1)]);
            }
            Sp300Command::SetLineSpacingOneTwelfth => out.extend_from_slice(&[0x1B, 0x7A, 0x30]),
            Sp300Command::SetLineSpacingN216(n) => {
                out.extend_from_slice(&[0x1B, 0x33, (*n).max(1)]);
            }
            Sp300Command::SetLineSpacingN144(n) => {
                out.extend_from_slice(&[0x1B, 0x79, (*n).max(1)]);
            }
            Sp300Command::BitImageSingleDensity(data) => {
                if data.is_empty() {
                    return;
                }
                let len = data.len().min(200);
                out.extend_from_slice(&[0x1B, 0x4B, len as u8, 0x00]);
                out.extend_from_slice(&data[..len]);
            }
            Sp300Command::BitImageDoubleDensity(data) => {
                if data.is_empty() {
                    return;
                }
                let len = data.len().min(400);
                let n1 = (len & 0xFF) as u8;
                let n2 = ((len >> 8) & 0xFF) as u8;
                out.extend_from_slice(&[0x1B, 0x4C, n1, n2]);
                out.extend_from_slice(&data[..len]);
            }

            Sp300Command::DefineDownloadChars { first, last, chars } => {
                if chars.is_empty() {
                    return;
                }
                out.extend_from_slice(&[0x1B, 0x26, 0x00, *first, *last]);
                for ch in chars {
                    out.push(ch.m0);
                    out.extend_from_slice(&ch.columns);
                }
            }
            Sp300Command::SetDownloadCharsetEnabled(on) => {
                out.extend_from_slice(&[0x1B, 0x25, if *on { 0x31 } else { 0x30 }]);
            }

            Sp300Command::SetPeripheralPulse {
                on_tens_ms,
                delay_tens_ms,
            } => {
                out.extend_from_slice(&[
                    0x1B,
                    0x07,
                    (*on_tens_ms).clamp(1, 127),
                    (*delay_tens_ms).clamp(1, 127),
                ]);
            }
            Sp300Command::DrivePeripheral1Deferred => out.push(0x07),
            Sp300Command::DrivePeripheral1Immediate => out.push(0x1C),
            Sp300Command::DrivePeripheral2Immediate => out.push(0x1A),

            Sp300Command::SoundBuzzer => out.push(0x1E),
            Sp300Command::CancelAndInit => out.push(0x18),
            Sp300Command::SetUnidirectional(on) => {
                out.extend_from_slice(&[0x1B, 0x55, if *on { 0x31 } else { 0x30 }]);
            }
            Sp300Command::Initialize => out.extend_from_slice(&[0x1B, 0x40]),
            Sp300Command::Enquiry => out.push(0x05),
            Sp300Command::EnterStxEtx => out.push(0x02),
            Sp300Command::TerminateStxEtx => out.push(0x03),
            Sp300Command::AutoCut { partial } => {
                out.extend_from_slice(&[0x1B, 0x64, if *partial { 0x31 } else { 0x30 }]);
            }
            Sp300Command::ValidationPrint(data) => {
                out.push(0x1D);
                let len = data.len().min(32);
                out.extend_from_slice(&data[..len]);
                out.push(0x0A);
            }
            Sp300Command::RawBytes(bytes) => {
                out.extend_from_slice(bytes);
            }
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        self.encode_into(&mut buf);
        buf
    }
}

/// Encode a slice of commands into a single raw byte buffer.
pub fn encode_stream(commands: &[Sp300Command]) -> Vec<u8> {
    let mut out = Vec::new();
    for cmd in commands {
        cmd.encode_into(&mut out);
    }
    out
}
