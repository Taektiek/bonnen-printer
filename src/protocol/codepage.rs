use serde::{Deserialize, Serialize};

use super::commands::InternationalCharset;

/// Character code tables selected by DIP switches SW2-1 and SW2-2 (Manual Ch. 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CodePage {
    /// 8.1 U.S.A. & Europe (DIP SW2-1: ON, SW2-2: ON)
    #[default]
    UsaEurope,
    /// 8.2 IBM Character Set #1 (DIP SW2-1: OFF, SW2-2: ON)
    Ibm1,
    /// 8.3 IBM Character Set #2 (DIP SW2-1: ON, SW2-2: OFF)
    Ibm2,
    /// 8.4 Japan (DIP SW2-1: OFF, SW2-2: OFF)
    Japan,
}

impl CodePage {
    pub const ALL: [CodePage; 4] = [Self::UsaEurope, Self::Ibm1, Self::Ibm2, Self::Japan];

    pub fn label_nl(self) -> &'static str {
        match self {
            Self::UsaEurope => "V.S. & Europa (DIP 2-1: AAN, 2-2: AAN)",
            Self::Ibm1 => "IBM Tekenset #1 (DIP 2-1: UIT, 2-2: AAN)",
            Self::Ibm2 => "IBM Tekenset #2 (DIP 2-1: AAN, 2-2: UIT)",
            Self::Japan => "Japan / Katakana (DIP 2-1: UIT, 2-2: UIT)",
        }
    }
}

/// Result of encoding a UTF-8 string into SP300 bytes.
#[derive(Debug, Clone, Default)]
pub struct EncodedText {
    pub bytes: Vec<u8>,
    /// Characters that were approximated or replaced with `?`.
    pub fallbacks: Vec<(char, String)>,
}

/// Entry for the UI symbol picker.
#[derive(Debug, Clone, Copy)]
pub struct SymbolEntry {
    pub code: u8,
    pub display: char,
    pub label: &'static str,
}

/// Returns the international override character for `code` (Manual p. 63, section 8.5).
pub fn international_override(cs: InternationalCharset, code: u8) -> Option<char> {
    match (cs, code) {
        (InternationalCharset::Usa, _) => None,

        (InternationalCharset::France, 0x40) => Some('à'),
        (InternationalCharset::France, 0x5B) => Some('°'),
        (InternationalCharset::France, 0x5C) => Some('ç'),
        (InternationalCharset::France, 0x5D) => Some('§'),
        (InternationalCharset::France, 0x7B) => Some('é'),
        (InternationalCharset::France, 0x7C) => Some('ù'),
        (InternationalCharset::France, 0x7D) => Some('è'),
        (InternationalCharset::France, 0x7E) => Some('¨'),

        (InternationalCharset::Germany, 0x40) => Some('§'),
        (InternationalCharset::Germany, 0x5B) => Some('Ä'),
        (InternationalCharset::Germany, 0x5C) => Some('Ö'),
        (InternationalCharset::Germany, 0x5D) => Some('Ü'),
        (InternationalCharset::Germany, 0x7B) => Some('ä'),
        (InternationalCharset::Germany, 0x7C) => Some('ö'),
        (InternationalCharset::Germany, 0x7D) => Some('ü'),
        (InternationalCharset::Germany, 0x7E) => Some('ß'),

        (InternationalCharset::England, 0x23) => Some('£'),

        (InternationalCharset::Denmark, 0x5B) => Some('Æ'),
        (InternationalCharset::Denmark, 0x5C) => Some('Ø'),
        (InternationalCharset::Denmark, 0x5D) => Some('Å'),
        (InternationalCharset::Denmark, 0x7B) => Some('æ'),
        (InternationalCharset::Denmark, 0x7C) => Some('ø'),
        (InternationalCharset::Denmark, 0x7D) => Some('å'),

        (InternationalCharset::Sweden, 0x24) => Some('¤'),
        (InternationalCharset::Sweden, 0x40) => Some('É'),
        (InternationalCharset::Sweden, 0x5B) => Some('Ä'),
        (InternationalCharset::Sweden, 0x5C) => Some('Ö'),
        (InternationalCharset::Sweden, 0x5D) => Some('Å'),
        (InternationalCharset::Sweden, 0x5E) => Some('Ü'),
        (InternationalCharset::Sweden, 0x60) => Some('é'),
        (InternationalCharset::Sweden, 0x7B) => Some('ä'),
        (InternationalCharset::Sweden, 0x7C) => Some('ö'),
        (InternationalCharset::Sweden, 0x7D) => Some('å'),
        (InternationalCharset::Sweden, 0x7E) => Some('ü'),

        (InternationalCharset::Italy, 0x5B) => Some('°'),
        (InternationalCharset::Italy, 0x5D) => Some('é'),
        (InternationalCharset::Italy, 0x7B) => Some('ù'),
        (InternationalCharset::Italy, 0x7C) => Some('à'),
        (InternationalCharset::Italy, 0x7D) => Some('ò'),
        (InternationalCharset::Italy, 0x7E) => Some('ì'),

        (InternationalCharset::Spain, 0x23) => Some('₧'),
        (InternationalCharset::Spain, 0x5B) => Some('¡'),
        (InternationalCharset::Spain, 0x5C) => Some('Ñ'),
        (InternationalCharset::Spain, 0x5D) => Some('¿'),
        (InternationalCharset::Spain, 0x7B) => Some('¨'),
        (InternationalCharset::Spain, 0x7C) => Some('ñ'),

        (InternationalCharset::Japan, 0x5C) => Some('¥'),

        _ => None,
    }
}

/// High-byte mapping for U.S.A. & Europe (Manual 8.1, p. 56).
const USA_EUROPE_HIGH: &[(u8, char)] = &[
    // Box & line primitives (0x80..=0x9F)
    (0x80, ' '),
    (0x81, '│'),
    (0x82, '─'),
    (0x8C, '├'),
    (0x8E, '└'),
    (0x8F, '┐'),
    (0x90, '┘'),
    (0x91, '┌'),
    (0x96, '╱'),
    (0x97, '╲'),
    (0x9B, '┴'),
    (0x9C, '┬'),
    (0x9D, '┤'),
    (0x9F, '╳'),
    // Accented & currency (0xA0..=0xDF)
    (0xA0, 'Ä'),
    (0xA1, 'Ö'),
    (0xA2, 'Ü'),
    (0xA3, 'ß'),
    (0xA4, '§'),
    (0xA5, 'ª'),
    (0xA6, 'º'),
    (0xA7, 'ƒ'),
    (0xA8, '¢'),
    (0xA9, '½'),
    (0xAC, '¥'),
    (0xAD, '¼'),
    (0xAE, 'Ā'),
    (0xAF, 'ë'),
    (0xB0, 'é'),
    (0xB1, 'è'),
    (0xB2, 'ē'),
    (0xB3, 'ê'),
    (0xB4, 'ï'),
    (0xB5, 'í'),
    (0xB6, 'ì'),
    (0xB7, 'ī'),
    (0xB8, 'î'),
    (0xB9, 'ö'),
    (0xBA, 'ó'),
    (0xBB, 'ò'),
    (0xBC, 'ō'),
    (0xBD, 'ô'),
    (0xBE, 'ü'),
    (0xBF, 'ú'),
    (0xC0, 'ù'),
    (0xC1, 'ū'),
    (0xC2, 'û'),
    (0xC3, 'ç'),
    (0xC4, '¿'),
    (0xC5, 'Ñ'),
    (0xC6, 'ñ'),
    (0xC7, 'Ē'),
    (0xC9, '¡'),
    (0xCA, 'Å'),
    (0xCB, 'φ'),
    (0xCC, 'θ'),
    (0xCD, 'ä'),
    (0xCE, 'á'),
    (0xCF, 'à'),
    (0xD0, 'ā'),
    (0xD1, 'â'),
    (0xD2, '°'),
    (0xD5, 'Ω'),
    (0xD6, 'μ'),
    (0xD7, 'Σ'),
    (0xD8, 'σ'),
    (0xDC, '∞'),
    (0xDD, '±'),
    (0xDE, '÷'),
    (0xDF, 'π'),
    // Blocks & arrows (0xE0..=0xFF)
    (0xE8, '■'),
    (0xE9, '▒'),
    (0xEA, '┴'),
    (0xEB, '←'),
    (0xEC, '↑'),
    (0xED, '→'),
    (0xEE, '↓'),
    (0xEF, '╭'),
    (0xF0, '┬'),
    (0xFD, '╰'),
    (0xFE, '╯'),
    (0xFF, '╮'),
];

/// High-byte mapping for IBM Character Set #2 (CP437, Manual 8.3, p. 60).
const IBM2_HIGH: &[(u8, char)] = &[
    (0x80, 'Ç'),
    (0x81, 'ü'),
    (0x82, 'é'),
    (0x83, 'â'),
    (0x84, 'ä'),
    (0x85, 'à'),
    (0x86, 'å'),
    (0x87, 'ç'),
    (0x88, 'ê'),
    (0x89, 'ë'),
    (0x8A, 'è'),
    (0x8B, 'ï'),
    (0x8C, 'î'),
    (0x8D, 'ì'),
    (0x8E, 'Ä'),
    (0x8F, 'Å'),
    (0x90, 'É'),
    (0x91, 'æ'),
    (0x92, 'Æ'),
    (0x93, 'ô'),
    (0x94, 'ö'),
    (0x95, 'ò'),
    (0x96, 'û'),
    (0x97, 'ù'),
    (0x98, 'ÿ'),
    (0x99, 'Ö'),
    (0x9A, 'Ü'),
    (0x9B, '¢'),
    (0x9C, '£'),
    (0x9D, '¥'),
    (0x9E, '₧'),
    (0x9F, 'ƒ'),
    (0xA0, 'á'),
    (0xA1, 'í'),
    (0xA2, 'ó'),
    (0xA3, 'ú'),
    (0xA4, 'ñ'),
    (0xA5, 'Ñ'),
    (0xA6, 'ª'),
    (0xA7, 'º'),
    (0xA8, '¿'),
    (0xA9, '⌐'),
    (0xAA, '¬'),
    (0xAB, '½'),
    (0xAC, '¼'),
    (0xAD, '¡'),
    (0xAE, '«'),
    (0xAF, '»'),
    (0xB0, '░'),
    (0xB1, '▒'),
    (0xB2, '▓'),
    (0xB3, '│'),
    (0xB4, '┤'),
    (0xB5, '╡'),
    (0xB6, '╢'),
    (0xB7, '╖'),
    (0xB8, '╕'),
    (0xB9, '╣'),
    (0xBA, '║'),
    (0xBB, '╗'),
    (0xBC, '╝'),
    (0xBD, '╜'),
    (0xBE, '╛'),
    (0xBF, '┐'),
    (0xC0, '└'),
    (0xC1, '┴'),
    (0xC2, '┬'),
    (0xC3, '├'),
    (0xC4, '─'),
    (0xC5, '┼'),
    (0xC6, '╞'),
    (0xC7, '╟'),
    (0xC8, '╚'),
    (0xC9, '╔'),
    (0xCA, '╩'),
    (0xCB, '╦'),
    (0xCC, '╠'),
    (0xCD, '═'),
    (0xCE, '╬'),
    (0xCF, '╧'),
    (0xD0, '╨'),
    (0xD1, '╤'),
    (0xD2, '╥'),
    (0xD3, '╙'),
    (0xD4, '╘'),
    (0xD5, '╒'),
    (0xD6, '╓'),
    (0xD7, '╫'),
    (0xD8, '╪'),
    (0xD9, '┘'),
    (0xDA, '┌'),
    (0xDB, '█'),
    (0xDC, '▄'),
    (0xDD, '▌'),
    (0xDE, '▐'),
    (0xDF, '▀'),
    (0xE0, 'α'),
    (0xE1, 'ß'),
    (0xE2, 'Γ'),
    (0xE3, 'π'),
    (0xE4, 'Σ'),
    (0xE5, 'σ'),
    (0xE6, 'μ'),
    (0xE7, 'τ'),
    (0xE8, 'Φ'),
    (0xE9, 'Θ'),
    (0xEA, 'Ω'),
    (0xEB, 'δ'),
    (0xEC, '∞'),
    (0xED, 'φ'),
    (0xEE, 'ε'),
    (0xEF, '∩'),
    (0xF0, '≡'),
    (0xF1, '±'),
    (0xF2, '≥'),
    (0xF3, '≤'),
    (0xF4, '⌠'),
    (0xF5, '⌡'),
    (0xF6, '÷'),
    (0xF7, '≈'),
    (0xF8, '°'),
    (0xF9, '∙'),
    (0xFA, '·'),
    (0xFB, '√'),
    (0xFC, 'ⁿ'),
    (0xFD, '²'),
    (0xFE, '■'),
];

/// Decode a single SP300 byte back to a Unicode character for preview/display.
pub fn decode_byte(codepage: CodePage, intl: InternationalCharset, byte: u8) -> char {
    if (0x20..=0x7E).contains(&byte) {
        if let Some(ov) = international_override(intl, byte) {
            return ov;
        }
        if codepage == CodePage::Japan && byte == 0x5C {
            return '¥';
        }
        return byte as char;
    }
    if byte == 0x7F && matches!(codepage, CodePage::UsaEurope | CodePage::Japan) {
        return '▒';
    }
    if codepage == CodePage::Ibm2 {
        match byte {
            0x03 => return '♥',
            0x04 => return '♦',
            0x05 => return '♣',
            0x06 => return '♠',
            0x15 => return '§',
            _ => {}
        }
    }

    match codepage {
        CodePage::UsaEurope => USA_EUROPE_HIGH
            .iter()
            .find(|(b, _)| *b == byte)
            .map(|(_, c)| *c)
            .unwrap_or('·'),
        CodePage::Ibm1 => {
            if byte < 0xA0 {
                ' '
            } else {
                IBM2_HIGH
                    .iter()
                    .find(|(b, _)| *b == byte)
                    .map(|(_, c)| *c)
                    .unwrap_or('·')
            }
        }
        CodePage::Ibm2 => IBM2_HIGH
            .iter()
            .find(|(b, _)| *b == byte)
            .map(|(_, c)| *c)
            .unwrap_or('·'),
        CodePage::Japan => {
            if (0xA1..=0xDF).contains(&byte) {
                char::from_u32(0xFF61 + (byte - 0xA1) as u32).unwrap_or('·')
            } else {
                USA_EUROPE_HIGH
                    .iter()
                    .find(|(b, _)| *b == byte)
                    .map(|(_, c)| *c)
                    .unwrap_or('·')
            }
        }
    }
}

/// Encode a single Unicode character into the active SP300 code page + international set.
pub fn encode_char(codepage: CodePage, intl: InternationalCharset, ch: char) -> Option<u8> {
    // 1. Check international character overrides first (0x23..0x7E).
    for code in [
        0x23u8, 0x24, 0x40, 0x5B, 0x5C, 0x5D, 0x5E, 0x60, 0x7B, 0x7C, 0x7D, 0x7E,
    ] {
        if international_override(intl, code) == Some(ch) {
            return Some(code);
        }
    }

    // 2. Standard printable ASCII (provided not overridden by international set).
    if ch.is_ascii() {
        let b = ch as u8;
        if (0x20..=0x7E).contains(&b) {
            if international_override(intl, b).is_none()
                && !(codepage == CodePage::Japan && b == 0x5C)
            {
                return Some(b);
            }
        }
    }

    // 3. Codepage high-byte lookup.
    match codepage {
        CodePage::UsaEurope => {
            if ch == '▒' {
                return Some(0x7F);
            }
            USA_EUROPE_HIGH
                .iter()
                .find(|(_, c)| *c == ch)
                .map(|(b, _)| *b)
        }
        CodePage::Ibm1 => IBM2_HIGH
            .iter()
            .find(|(b, c)| *b >= 0xA0 && *c == ch)
            .map(|(b, _)| *b),
        CodePage::Ibm2 => {
            match ch {
                '♥' => return Some(0x03),
                '♦' => return Some(0x04),
                '♣' => return Some(0x05),
                '♠' => return Some(0x06),
                '§' => return Some(0x15),
                _ => {}
            }
            IBM2_HIGH.iter().find(|(_, c)| *c == ch).map(|(b, _)| *b)
        }
        CodePage::Japan => {
            if ch == '¥' {
                return Some(0x5C);
            }
            let u = ch as u32;
            if (0xFF61..=0xFF9F).contains(&u) {
                return Some((u - 0xFF61 + 0xA1) as u8);
            }
            USA_EUROPE_HIGH
                .iter()
                .find(|(_, c)| *c == ch)
                .map(|(b, _)| *b)
        }
    }
}

/// Smart ASCII fallback for characters not present in the SP300 ROM (e.g. `€`, smart quotes).
fn fallback_ascii(ch: char) -> Option<&'static str> {
    match ch {
        '€' => Some("EUR"),
        '£' => Some("GBP"),
        '‘' | '’' | '‚' => Some("'"),
        '“' | '”' | '„' => Some("\""),
        '–' | '—' | '−' => Some("-"),
        '…' => Some("..."),
        '•' => Some("*"),
        '×' => Some("x"),
        '©' => Some("(c)"),
        '®' => Some("(R)"),
        '™' => Some("TM"),
        'É' => Some("E"),
        'È' => Some("E"),
        'Ê' => Some("E"),
        'Ë' => Some("E"),
        'Á' => Some("A"),
        'À' => Some("A"),
        'Â' => Some("A"),
        'Í' => Some("I"),
        'Ì' => Some("I"),
        'Î' => Some("I"),
        'Ï' => Some("I"),
        'Ó' => Some("O"),
        'Ò' => Some("O"),
        'Ô' => Some("O"),
        'Ú' => Some("U"),
        'Ù' => Some("U"),
        'Û' => Some("U"),
        'Ç' => Some("C"),
        'ÿ' => Some("y"),
        'Ÿ' => Some("Y"),
        'Ĳ' => Some("IJ"),
        'ĳ' => Some("ij"),
        '\u{00A0}' => Some(" "), // non-breaking space
        _ => None,
    }
}

/// Encode a UTF-8 string to SP300 bytes with automatic codepage translation & fallbacks.
pub fn encode_text(codepage: CodePage, intl: InternationalCharset, text: &str) -> EncodedText {
    let mut res = EncodedText::default();
    for ch in text.chars() {
        if ch == '\t' {
            res.bytes.push(0x09);
            continue;
        }
        if let Some(b) = encode_char(codepage, intl, ch) {
            res.bytes.push(b);
        } else if let Some(fb) = fallback_ascii(ch) {
            for fb_ch in fb.chars() {
                res.bytes.push(encode_char(codepage, intl, fb_ch).unwrap_or(b'?'));
            }
            res.fallbacks.push((ch, fb.to_string()));
        } else {
            res.bytes.push(b'?');
            res.fallbacks.push((ch, "?".to_string()));
        }
    }
    res
}

/// Curated symbol palette for the Dutch GUI symbol picker based on the active codepage.
pub fn picker_symbols(codepage: CodePage) -> Vec<SymbolEntry> {
    match codepage {
        CodePage::UsaEurope | CodePage::Japan => vec![
            SymbolEntry { code: 0xB0, display: 'é', label: "e aigu" },
            SymbolEntry { code: 0xB1, display: 'è', label: "e grave" },
            SymbolEntry { code: 0xAF, display: 'ë', label: "e trema" },
            SymbolEntry { code: 0xB3, display: 'ê', label: "e circumflex" },
            SymbolEntry { code: 0xB4, display: 'ï', label: "i trema" },
            SymbolEntry { code: 0xB9, display: 'ö', label: "o trema" },
            SymbolEntry { code: 0xBE, display: 'ü', label: "u trema" },
            SymbolEntry { code: 0xCD, display: 'ä', label: "a trema" },
            SymbolEntry { code: 0xC3, display: 'ç', label: "c cedille" },
            SymbolEntry { code: 0xA3, display: 'ß', label: "Ringel-S" },
            SymbolEntry { code: 0xA4, display: '§', label: "Paragraaf" },
            SymbolEntry { code: 0xA7, display: 'ƒ', label: "Gulden" },
            SymbolEntry { code: 0xA8, display: '¢', label: "Cent" },
            SymbolEntry { code: 0xAC, display: '¥', label: "Yen" },
            SymbolEntry { code: 0xA9, display: '½', label: "Half" },
            SymbolEntry { code: 0xAD, display: '¼', label: "Kwart" },
            SymbolEntry { code: 0xD2, display: '°', label: "Graden" },
            SymbolEntry { code: 0xDD, display: '±', label: "Plusminus" },
            SymbolEntry { code: 0xDE, display: '÷', label: "Delen" },
            SymbolEntry { code: 0xDF, display: 'π', label: "Pi" },
            SymbolEntry { code: 0xD5, display: 'Ω', label: "Ohm" },
            SymbolEntry { code: 0xD6, display: 'μ', label: "Micro" },
            SymbolEntry { code: 0xDC, display: '∞', label: "Oneindig" },
            SymbolEntry { code: 0x82, display: '─', label: "Lijn horiz." },
            SymbolEntry { code: 0x81, display: '│', label: "Lijn vert." },
            SymbolEntry { code: 0x91, display: '┌', label: "Hoek LB" },
            SymbolEntry { code: 0x8F, display: '┐', label: "Hoek RB" },
            SymbolEntry { code: 0x8E, display: '└', label: "Hoek LO" },
            SymbolEntry { code: 0x90, display: '┘', label: "Hoek RO" },
            SymbolEntry { code: 0xE8, display: '■', label: "Blok" },
            SymbolEntry { code: 0xE9, display: '▒', label: "Arcering" },
            SymbolEntry { code: 0xEB, display: '←', label: "Pijl links" },
            SymbolEntry { code: 0xEC, display: '↑', label: "Pijl omhoog" },
            SymbolEntry { code: 0xED, display: '→', label: "Pijl rechts" },
            SymbolEntry { code: 0xEE, display: '↓', label: "Pijl omlaag" },
        ],
        CodePage::Ibm1 | CodePage::Ibm2 => vec![
            SymbolEntry { code: 0x82, display: 'é', label: "e aigu" },
            SymbolEntry { code: 0x89, display: 'ë', label: "e trema" },
            SymbolEntry { code: 0x8B, display: 'ï', label: "i trema" },
            SymbolEntry { code: 0x94, display: 'ö', label: "o trema" },
            SymbolEntry { code: 0x81, display: 'ü', label: "u trema" },
            SymbolEntry { code: 0x84, display: 'ä', label: "a trema" },
            SymbolEntry { code: 0x9F, display: 'ƒ', label: "Gulden" },
            SymbolEntry { code: 0x9C, display: '£', label: "Pond" },
            SymbolEntry { code: 0xAB, display: '½', label: "Half" },
            SymbolEntry { code: 0xAC, display: '¼', label: "Kwart" },
            SymbolEntry { code: 0xF8, display: '°', label: "Graden" },
            SymbolEntry { code: 0xF1, display: '±', label: "Plusminus" },
            SymbolEntry { code: 0xC4, display: '─', label: "Lijn horiz." },
            SymbolEntry { code: 0xB3, display: '│', label: "Lijn vert." },
            SymbolEntry { code: 0xDA, display: '┌', label: "Hoek LB" },
            SymbolEntry { code: 0xBF, display: '┐', label: "Hoek RB" },
            SymbolEntry { code: 0xC0, display: '└', label: "Hoek LO" },
            SymbolEntry { code: 0xD9, display: '┘', label: "Hoek RO" },
            SymbolEntry { code: 0xCD, display: '═', label: "Dubbel horiz." },
            SymbolEntry { code: 0xBA, display: '║', label: "Dubbel vert." },
            SymbolEntry { code: 0xC9, display: '╔', label: "Dubbel LB" },
            SymbolEntry { code: 0xBB, display: '╗', label: "Dubbel RB" },
            SymbolEntry { code: 0xC8, display: '╚', label: "Dubbel LO" },
            SymbolEntry { code: 0xBC, display: '╝', label: "Dubbel RO" },
            SymbolEntry { code: 0xB0, display: '░', label: "Licht raster" },
            SymbolEntry { code: 0xB1, display: '▒', label: "Midden raster" },
            SymbolEntry { code: 0xB2, display: '▓', label: "Donker raster" },
            SymbolEntry { code: 0xDB, display: '█', label: "Vol blok" },
        ],
    }
}
