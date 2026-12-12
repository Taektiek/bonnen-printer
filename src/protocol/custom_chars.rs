use serde::{Deserialize, Serialize};

use super::commands::{DownloadCharPayload, Sp300Command};

/// Maximum number of downloadable characters the Star SP300 RAM holds (Manual p. 46).
pub const MAX_CUSTOM_CHARS: usize = 10;

/// Valid character code range for downloadable characters (Manual p. 46: 0x21..=0x7F).
pub const MIN_CUSTOM_CHAR_CODE: u8 = 0x21;
pub const MAX_CUSTOM_CHAR_CODE: u8 = 0x7F;

/// A single custom downloadable character editable in the pixel editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomGlyph {
    /// ASCII character slot (`0x21` '!' through `0x7F`).
    pub code: u8,
    pub label: String,
    /// `true` = 7×9 half-dot mode (7 columns, no horizontally adjacent dots);
    /// `false` = 5×9 mode (5 columns, adjacent dots allowed).
    pub is_7x9: bool,
    /// Pin alignment: `false` => `m0 = 0x80` (pins 1..8, pin 9 unused, default for normal glyphs);
    /// `true` => `m0 = 0x00` (pins 2..9, pin 1 unused, for descenders).
    pub descender_shift: bool,
    /// Column bitmaps (up to 7 columns; each byte has MSB bit 7 = top dot, LSB bit 0 = bottom dot).
    pub columns: [u8; 7],
}

impl CustomGlyph {
    pub fn new(code: u8, label: impl Into<String>) -> Self {
        Self {
            code: code.clamp(MIN_CUSTOM_CHAR_CODE, MAX_CUSTOM_CHAR_CODE),
            label: label.into(),
            is_7x9: true,
            descender_shift: false,
            columns: [0u8; 7],
        }
    }

    pub fn active_width(&self) -> usize {
        if self.is_7x9 { 7 } else { 5 }
    }

    pub fn get_dot(&self, col: usize, row: usize) -> bool {
        if col >= self.active_width() || row >= 8 {
            return false;
        }
        (self.columns[col] & (1 << (7 - row))) != 0
    }

    /// Returns `true` if setting `(col, row)` would violate the 7×9 half-dot
    /// non-adjacent horizontal dot rule (Manual p. 46).
    pub fn has_adjacent_conflict(&self, col: usize, row: usize) -> bool {
        if !self.is_7x9 || col >= 7 || row >= 8 {
            return false;
        }
        let left = col > 0 && self.get_dot(col - 1, row);
        let right = col + 1 < 7 && self.get_dot(col + 1, row);
        left || right
    }

    /// Set or clear a dot. In 7×9 mode, setting a dot automatically clears
    /// horizontally adjacent dots to uphold the SP300 hardware constraint.
    pub fn set_dot_enforced(&mut self, col: usize, row: usize, on: bool) {
        if col >= self.active_width() || row >= 8 {
            return;
        }
        let mask = 1u8 << (7 - row);
        if on {
            self.columns[col] |= mask;
            if self.is_7x9 {
                if col > 0 {
                    self.columns[col - 1] &= !mask;
                }
                if col + 1 < 7 {
                    self.columns[col + 1] &= !mask;
                }
            }
        } else {
            self.columns[col] &= !mask;
        }
    }

    /// Remove any horizontally adjacent dots in 7×9 mode.
    pub fn sanitize(&mut self) {
        if !self.is_7x9 {
            return;
        }
        for row in 0..8 {
            let mask = 1u8 << (7 - row);
            for col in 1..7 {
                if (self.columns[col - 1] & mask) != 0 && (self.columns[col] & mask) != 0 {
                    self.columns[col] &= !mask;
                }
            }
        }
    }

    pub fn to_payload(&self) -> DownloadCharPayload {
        let mut clean = self.clone();
        clean.sanitize();
        let m0 = if clean.descender_shift { 0x00 } else { 0x80 };
        let width = clean.active_width();
        DownloadCharPayload {
            m0,
            columns: clean.columns[..width].to_vec(),
        }
    }
}

/// Collection of up to 10 custom downloadable characters for a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CustomGlyphBank {
    pub glyphs: Vec<CustomGlyph>,
}

impl CustomGlyphBank {
    /// Pre-populated example bank with a smiley (`!`) and heart (`"`) compliant with 7×9 half-dot rules.
    pub fn with_examples() -> Self {
        let mut smiley = CustomGlyph::new(b'!', "Smiley");
        // From Manual p. 47-48 example (code 0x23)
        smiley.columns = [0x3C, 0x42, 0xA5, 0x00, 0xA5, 0x42, 0x3C];

        let mut euro = CustomGlyph::new(b'$', "Euro-teken");
        // Custom 7x9 half-dot Euro glyph (no horizontally adjacent dots!)
        euro.columns = [0x14, 0x3E, 0x54, 0x82, 0x54, 0x00, 0x42];
        euro.sanitize();

        Self {
            glyphs: vec![smiley, euro],
        }
    }

    pub fn add_glyph(&mut self, glyph: CustomGlyph) -> Result<(), &'static str> {
        if self.glyphs.len() >= MAX_CUSTOM_CHARS {
            return Err("Maximaal 10 eigen tekens toegestaan in SP300 RAM.");
        }
        if self.glyphs.iter().any(|g| g.code == glyph.code) {
            return Err("Dit ASCII-teken is al in gebruik.");
        }
        self.glyphs.push(glyph);
        self.glyphs.sort_by_key(|g| g.code);
        Ok(())
    }

    pub fn find(&self, code: u8) -> Option<&CustomGlyph> {
        self.glyphs.iter().find(|g| g.code == code)
    }

    /// Build `ESC & <0>` definition commands for all stored custom glyphs.
    pub fn to_define_commands(&self) -> Vec<Sp300Command> {
        let mut cmds = Vec::new();
        for g in self.glyphs.iter().take(MAX_CUSTOM_CHARS) {
            cmds.push(Sp300Command::DefineDownloadChars {
                first: g.code,
                last: g.code,
                chars: vec![g.to_payload()],
            });
        }
        cmds
    }
}
