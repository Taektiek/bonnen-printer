use super::commands::{FontKind, InternationalCharset};

/// One decoded instruction from a raw Star SP300 byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedOp {
    pub offset: usize,
    pub raw: Vec<u8>,
    pub mnemonic: String,
    pub description_nl: String,
}

/// Format raw bytes as a classic 16-byte-per-row hex dump (similar to Manual Fig. 1-3).
pub fn format_hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (row_idx, chunk) in bytes.chunks(16).enumerate() {
        let addr = row_idx * 16;
        out.push_str(&format!("{addr:04X}: "));
        for i in 0..16 {
            if i < chunk.len() {
                out.push_str(&format!("{:02X} ", chunk[i]));
            } else {
                out.push_str("   ");
            }
            if i == 7 {
                out.push(' ');
            }
        }
        out.push_str(" |");
        for &b in chunk {
            if (0x20..=0x7E).contains(&b) {
                out.push(b as char);
            } else {
                out.push('.');
            }
        }
        out.push_str("|\n");
    }
    out
}

/// Disassemble a raw SP300 byte stream into human-readable Dutch operations.
pub fn decode_stream(bytes: &[u8]) -> Vec<DecodedOp> {
    let mut ops = Vec::new();
    let mut i = 0;
    let mut active_font = FontKind::Font7x9HalfDot;

    while i < bytes.len() {
        let start = i;
        let b = bytes[i];
        match b {
            0x0A => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<LF>".into(),
                    description_nl: "Regeldoorvoer (print regel)".into(),
                });
                i += 1;
            }
            0x0D => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<CR>".into(),
                    description_nl: "Carriage Return (regeldoorvoer)".into(),
                });
                i += 1;
            }
            0x0C => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<FF>".into(),
                    description_nl: "Paginadoorvoer (Form Feed)".into(),
                });
                i += 1;
            }
            0x09 => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<HT>".into(),
                    description_nl: "Horizontale tab".into(),
                });
                i += 1;
            }
            0x0B => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<VT>".into(),
                    description_nl: "Verticale tab".into(),
                });
                i += 1;
            }
            0x0E => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<SO>".into(),
                    description_nl: "Dubbel-breed AAN".into(),
                });
                i += 1;
            }
            0x14 => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<DC4>".into(),
                    description_nl: "Dubbel-breed UIT".into(),
                });
                i += 1;
            }
            0x0F => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<SI>".into(),
                    description_nl: "Omgekeerd printen AAN".into(),
                });
                i += 1;
            }
            0x12 => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<DC2>".into(),
                    description_nl: "Omgekeerd printen UIT".into(),
                });
                i += 1;
            }
            0x1E => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<RS>".into(),
                    description_nl: "Zoemer / pieptoon".into(),
                });
                i += 1;
            }
            0x18 => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<CAN>".into(),
                    description_nl: "Buffer wissen & initialiseren".into(),
                });
                i += 1;
            }
            0x05 => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<ENQ>".into(),
                    description_nl: "Status opvragen".into(),
                });
                i += 1;
            }
            0x07 => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<BEL>".into(),
                    description_nl: "Kassalade 1 (uitgesteld)".into(),
                });
                i += 1;
            }
            0x1C => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: "<FS>".into(),
                    description_nl: "Kassalade 1 (direct)".into(),
                });
                i += 1;
            }
            0x1A | 0x19 => {
                ops.push(DecodedOp {
                    offset: start,
                    raw: vec![b],
                    mnemonic: if b == 0x1A { "<SUB>" } else { "<EM>" }.into(),
                    description_nl: "Kassalade 2 (direct)".into(),
                });
                i += 1;
            }
            0x1B => {
                if i + 1 >= bytes.len() {
                    ops.push(DecodedOp {
                        offset: start,
                        raw: vec![b],
                        mnemonic: "<ESC> ?".into(),
                        description_nl: "Onvolledige ESC-sequentie".into(),
                    });
                    break;
                }
                let cmd = bytes[i + 1];
                match cmd {
                    0x40 => {
                        active_font = FontKind::Font7x9HalfDot;
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: "ESC @".into(),
                            description_nl: "Printer initialiseren".into(),
                        });
                        i += 2;
                    }
                    0x4D => {
                        active_font = FontKind::Font7x9HalfDot;
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: "ESC M".into(),
                            description_nl: "Lettertype 7×9 (half-dot)".into(),
                        });
                        i += 2;
                    }
                    0x50 => {
                        active_font = FontKind::Font5x9TwoPulse;
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: "ESC P".into(),
                            description_nl: "Lettertype 5×9 (2 pulsen)".into(),
                        });
                        i += 2;
                    }
                    0x3A => {
                        active_font = FontKind::Font5x9ThreePulse;
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: "ESC :".into(),
                            description_nl: "Lettertype 5×9 (3 pulsen)".into(),
                        });
                        i += 2;
                    }
                    0x45 | 0x46 => {
                        let on = cmd == 0x45;
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: if on { "ESC E" } else { "ESC F" }.into(),
                            description_nl: if on {
                                "Vet / benadrukt AAN"
                            } else {
                                "Vet / benadrukt UIT"
                            }
                            .into(),
                        });
                        i += 2;
                    }
                    0x34 | 0x35 => {
                        let on = cmd == 0x34;
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: if on { "ESC 4" } else { "ESC 5" }.into(),
                            description_nl: if on {
                                "Gemarkeerd (invers) AAN"
                            } else {
                                "Gemarkeerd (invers) UIT"
                            }
                            .into(),
                        });
                        i += 2;
                    }
                    0x30 => {
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: "ESC 0".into(),
                            description_nl: "Regelafstand 1/8 inch".into(),
                        });
                        i += 2;
                    }
                    0x31 => {
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: "ESC 1".into(),
                            description_nl: "Regelafstand 7/72 inch".into(),
                        });
                        i += 2;
                    }
                    0x32 => {
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: "ESC 2".into(),
                            description_nl: "Ingestelde n/72 inch regelafstand activeren".into(),
                        });
                        i += 2;
                    }
                    0x36 | 0x37 => {
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: format!("ESC {}", cmd as char),
                            description_nl: if cmd == 0x36 {
                                "IBM Tekenset #2"
                            } else {
                                "IBM Tekenset #1"
                            }
                            .into(),
                        });
                        i += 2;
                    }
                    0x4F => {
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: "ESC O".into(),
                            description_nl: "Ondermarge opheffen".into(),
                        });
                        i += 2;
                    }
                    // 3-byte ESC commands
                    0x52 | 0x57 | 0x68 | 0x2D | 0x5F | 0x7A | 0x61 | 0x6C | 0x51 | 0x4E
                    | 0x41 | 0x4A | 0x33 | 0x79 | 0x25 | 0x55 | 0x64
                        if i + 2 < bytes.len() =>
                    {
                        let n = bytes[i + 2];
                        let flag_on = n == 0x31 || n == 0x01;
                        let (mnemonic, desc) = match cmd {
                            0x52 => {
                                let name = InternationalCharset::from_code(n)
                                    .map(|c| c.label_nl())
                                    .unwrap_or("Onbekend");
                                (
                                    format!("ESC R {n}"),
                                    format!("Internationale tekenset: {name}"),
                                )
                            }
                            0x57 => (
                                format!("ESC W {}", if flag_on { "1" } else { "0" }),
                                format!("Dubbel-breed {}", if flag_on { "AAN" } else { "UIT" }),
                            ),
                            0x68 => (
                                format!("ESC h {}", if flag_on { "1" } else { "0" }),
                                format!("Dubbel-hoog {}", if flag_on { "AAN" } else { "UIT" }),
                            ),
                            0x2D => (
                                format!("ESC - {}", if flag_on { "1" } else { "0" }),
                                format!("Onderstreept {}", if flag_on { "AAN" } else { "UIT" }),
                            ),
                            0x5F => (
                                format!("ESC _ {}", if flag_on { "1" } else { "0" }),
                                format!("Bovenstreept {}", if flag_on { "AAN" } else { "UIT" }),
                            ),
                            0x7A => (
                                format!("ESC z {}", if flag_on { "1" } else { "0" }),
                                if flag_on {
                                    "Regelafstand 1/6 inch".into()
                                } else {
                                    "Regelafstand 1/12 inch".into()
                                },
                            ),
                            0x61 => (format!("ESC a {n}"), format!("{n} regels doorvoeren")),
                            0x6C => (format!("ESC l {n}"), format!("Linkermarge kolom {n}")),
                            0x51 => (format!("ESC Q {n}"), format!("Rechtermarge kolom {n}")),
                            0x4E => (format!("ESC N {n}"), format!("Ondermarge {n} regels")),
                            0x41 => (
                                format!("ESC A {n}"),
                                format!("Definieer regelafstand {n}/72 inch"),
                            ),
                            0x4A => (
                                format!("ESC J {n}"),
                                format!("Eenmalige doorvoer {n}/72 inch"),
                            ),
                            0x33 => (
                                format!("ESC 3 {n}"),
                                format!("Regelafstand {n}/216 inch"),
                            ),
                            0x79 => (
                                format!("ESC y {n}"),
                                format!("Regelafstand {n}/144 inch"),
                            ),
                            0x25 => (
                                format!("ESC % {}", if flag_on { "1" } else { "0" }),
                                format!(
                                    "Eigen tekenset {}",
                                    if flag_on { "AAN" } else { "UIT" }
                                ),
                            ),
                            0x55 => (
                                format!("ESC U {}", if flag_on { "1" } else { "0" }),
                                if flag_on {
                                    "Unidirectioneel printen AAN".into()
                                } else {
                                    "Bidirectioneel printen AAN".into()
                                },
                            ),
                            0x64 => (
                                format!("ESC d {}", if flag_on { "1" } else { "0" }),
                                if flag_on {
                                    "Auto-cutter (gedeeltelijk snijden)".into()
                                } else {
                                    "Auto-cutter (volledig snijden)".into()
                                },
                            ),
                            _ => unreachable!(),
                        };
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 3].to_vec(),
                            mnemonic,
                            description_nl: desc,
                        });
                        i += 3;
                    }
                    // Bit-image commands ESC K / ESC L
                    0x4B | 0x4C if i + 3 < bytes.len() => {
                        let n1 = bytes[i + 2] as usize;
                        let n2 = bytes[i + 3] as usize;
                        let count = n1 + 256 * n2;
                        let end = (i + 4 + count).min(bytes.len());
                        let is_double = cmd == 0x4C;
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..end].to_vec(),
                            mnemonic: if is_double {
                                format!("ESC L ({count} kol.)")
                            } else {
                                format!("ESC K ({count} kol.)")
                            },
                            description_nl: if is_double {
                                format!("8-dots dubbele dichtheid bitmap ({count} half-dots)")
                            } else {
                                format!("8-dots enkele dichtheid bitmap ({count} dots)")
                            },
                        });
                        i = end;
                    }
                    // Downloadable character definition ESC & <0> n1 n2 ...
                    0x26 if i + 4 < bytes.len() && bytes[i + 2] == 0x00 => {
                        let n1 = bytes[i + 3];
                        let n2 = bytes[i + 4];
                        let count = if n2 >= n1 {
                            (n2 - n1) as usize + 1
                        } else {
                            0
                        };
                        let bytes_per_char = match active_font {
                            FontKind::Font7x9HalfDot => 8, // m0 + 7 cols
                            FontKind::Font5x9TwoPulse | FontKind::Font5x9ThreePulse => 6, // m0 + 5 cols
                        };
                        let end = (i + 5 + count * bytes_per_char).min(bytes.len());
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..end].to_vec(),
                            mnemonic: format!("ESC & 0 0x{n1:02X}..0x{n2:02X}"),
                            description_nl: format!(
                                "Definieer {count} eigen teken(s) (0x{n1:02X}–0x{n2:02X})"
                            ),
                        });
                        i = end;
                    }
                    // Tabs ESC D / ESC B terminated by 0x00
                    0x44 | 0x42 => {
                        let mut end = i + 2;
                        while end < bytes.len() && bytes[end] != 0x00 {
                            end += 1;
                        }
                        if end < bytes.len() {
                            end += 1;
                        }
                        let positions = &bytes[i + 2..end.saturating_sub(1)];
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..end].to_vec(),
                            mnemonic: format!("ESC {}", cmd as char),
                            description_nl: format!(
                                "{} tabposities: {:?}",
                                if cmd == 0x44 {
                                    "Horizontale"
                                } else {
                                    "Verticale"
                                },
                                positions
                            ),
                        });
                        i = end;
                    }
                    _ => {
                        ops.push(DecodedOp {
                            offset: start,
                            raw: bytes[i..i + 2].to_vec(),
                            mnemonic: format!("ESC 0x{cmd:02X}"),
                            description_nl: "Overige ESC-stuurcode".into(),
                        });
                        i += 2;
                    }
                }
            }
            _ => {
                // Collect consecutive printable/data bytes
                let mut end = i + 1;
                while end < bytes.len() {
                    let nb = bytes[end];
                    if matches!(
                        nb,
                        0x05 | 0x07
                            | 0x09
                            | 0x0A
                            | 0x0B
                            | 0x0C
                            | 0x0D
                            | 0x0E
                            | 0x0F
                            | 0x12
                            | 0x14
                            | 0x18
                            | 0x19
                            | 0x1A
                            | 0x1B
                            | 0x1C
                            | 0x1E
                    ) {
                        break;
                    }
                    end += 1;
                }
                let slice = &bytes[i..end];
                let preview: String = slice
                    .iter()
                    .map(|&c| {
                        if (0x20..=0x7E).contains(&c) {
                            c as char
                        } else {
                            '·'
                        }
                    })
                    .collect();
                ops.push(DecodedOp {
                    offset: start,
                    raw: slice.to_vec(),
                    mnemonic: format!("TEKST ({} B)", slice.len()),
                    description_nl: format!("\"{preview}\""),
                });
                i = end;
            }
        }
    }

    ops
}
