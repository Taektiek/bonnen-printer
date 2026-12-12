use serde::{Deserialize, Serialize};

/// Parsed 8-bit printer status byte returned after `<ENQ>` (0x05) (Manual pp. 15, 18, 19).
///
/// Bit layout:
/// - `b0`: Vertical parity error (1 = error)
/// - `b1`: Framing error (1 = error)
/// - `b2`: Mechanical error (1 = error — cover open, motor lock, cutter jam)
/// - `b3`: Paper empty (1 = empty)
/// - `b4`: Constantly 0
/// - `b5`: Buffer empty (1 = empty)
/// - `b6`: Buffer overflow (1 = overflow)
/// - `b7`: Compulsion switch high level (1 = switch ON)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrinterStatus {
    pub raw: u8,
    pub parity_error: bool,
    pub framing_error: bool,
    pub mechanical_error: bool,
    pub paper_empty: bool,
    pub buffer_empty: bool,
    pub buffer_overflow: bool,
    pub compulsion_switch_high: bool,
}

impl Default for PrinterStatus {
    fn default() -> Self {
        Self::from_byte(0b0010_0000) // Buffer empty, no errors
    }
}

impl PrinterStatus {
    pub fn from_byte(raw: u8) -> Self {
        Self {
            raw,
            parity_error: (raw & (1 << 0)) != 0,
            framing_error: (raw & (1 << 1)) != 0,
            mechanical_error: (raw & (1 << 2)) != 0,
            paper_empty: (raw & (1 << 3)) != 0,
            buffer_empty: (raw & (1 << 5)) != 0,
            buffer_overflow: (raw & (1 << 6)) != 0,
            compulsion_switch_high: (raw & (1 << 7)) != 0,
        }
    }

    pub fn to_byte(self) -> u8 {
        let mut b = 0u8;
        if self.parity_error {
            b |= 1 << 0;
        }
        if self.framing_error {
            b |= 1 << 1;
        }
        if self.mechanical_error {
            b |= 1 << 2;
        }
        if self.paper_empty {
            b |= 1 << 3;
        }
        if self.buffer_empty {
            b |= 1 << 5;
        }
        if self.buffer_overflow {
            b |= 1 << 6;
        }
        if self.compulsion_switch_high {
            b |= 1 << 7;
        }
        b
    }

    pub fn has_error(&self) -> bool {
        self.parity_error
            || self.framing_error
            || self.mechanical_error
            || self.paper_empty
            || self.buffer_overflow
    }

    pub fn summary_nl(&self) -> String {
        if !self.has_error() {
            if self.buffer_empty {
                return "Gereed (buffer leeg)".to_string();
            }
            return "Bezig met afdrukken".to_string();
        }
        let mut parts = Vec::new();
        if self.paper_empty {
            parts.push("Papier op");
        }
        if self.mechanical_error {
            parts.push("Mechanische fout / klep open");
        }
        if self.buffer_overflow {
            parts.push("Buffer overloop");
        }
        if self.framing_error {
            parts.push("Framing-fout");
        }
        if self.parity_error {
            parts.push("Pariteitsfout");
        }
        parts.join(", ")
    }
}
