use std::collections::HashMap;

use crate::document::profile::PrinterProfile;
use crate::protocol::codepage::decode_byte;
use crate::protocol::commands::{DownloadCharPayload, FontKind, Sp300Command};

use super::font5x7::glyph_columns_msb_top;

/// Non-ink hardware event marker recorded at a specific vertical Y dot position on the simulated strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperEventMarker {
    pub y_dot: usize,
    pub label_nl: String,
}

/// Maximum vertical dots rendered in the on-screen preview (~12 meters of receipt paper)
/// to keep memory usage bounded while printing remains completely unlimited.
pub const MAX_PREVIEW_HEIGHT_DOTS: usize = 16_000;

/// Authentic virtual dot-matrix paper strip produced by executing a `Sp300Command` stream.
#[derive(Debug, Clone)]
pub struct SimulatedPaper {
    /// Width in half-dot units (e.g. 420 = 35 cols * 12 half-dots).
    pub width_half_dots: usize,
    /// Height in vertical 1/72" dot rows.
    pub height_dots: usize,
    /// Ink strike intensity (0 = paper, 1..=255 = ink darkness) at `y * width_half_dots + x`.
    pub ink: Vec<u8>,
    /// Visual markers for buzzer, auto-cutter, drawer kick, etc.
    pub markers: Vec<PaperEventMarker>,
    /// True if the on-screen preview was truncated at `MAX_PREVIEW_HEIGHT_DOTS`.
    pub truncated: bool,
}

impl SimulatedPaper {
    fn new(width_half_dots: usize) -> Self {
        let initial_h = 40;
        Self {
            width_half_dots,
            height_dots: initial_h,
            ink: vec![0u8; width_half_dots * initial_h],
            markers: Vec::new(),
            truncated: false,
        }
    }

    fn ensure_height(&mut self, needed_h: usize) {
        let clamped = if needed_h > MAX_PREVIEW_HEIGHT_DOTS {
            self.truncated = true;
            MAX_PREVIEW_HEIGHT_DOTS
        } else {
            needed_h
        };
        if clamped > self.height_dots {
            self.height_dots = clamped;
            self.ink.resize(self.width_half_dots * self.height_dots, 0);
        }
    }

    fn strike(&mut self, x: usize, y: usize, amount: u8) {
        if y >= MAX_PREVIEW_HEIGHT_DOTS {
            self.truncated = true;
            return;
        }
        if x < self.width_half_dots {
            self.ensure_height(y + 1);
            let idx = y * self.width_half_dots + x;
            self.ink[idx] = self.ink[idx].saturating_add(amount);
        }
    }

    /// Render the dot-matrix paper strip to an RGBA8 image buffer with realistic pin-dot appearance.
    pub fn render_rgba(&self) -> (usize, usize, Vec<u8>) {
        // Horizontal: 1 pixel per half-dot (+ margins); Vertical: 2 pixels per dot row so aspect ratio is authentic
        let margin_x = 18usize;
        let margin_y = 14usize;
        let img_w = self.width_half_dots + margin_x * 2;
        let img_h = (self.height_dots * 2).max(120) + margin_y * 2;
        let mut rgba = vec![0u8; img_w * img_h * 4];

        // Fill warm receipt paper background with subtle horizontal fiber texture
        for y in 0..img_h {
            let grain: i16 = if y % 3 == 0 { -2 } else { 0 };
            let r = (249 + grain) as u8;
            let g = (246 + grain) as u8;
            let b = (238 + grain) as u8;
            for x in 0..img_w {
                let p = (y * img_w + x) * 4;
                rgba[p] = r;
                rgba[p + 1] = g;
                rgba[p + 2] = b;
                rgba[p + 3] = 255;
            }
        }

        // Subtle left/right printable area guide edges
        for y in 0..img_h {
            for edge_x in [margin_x.saturating_sub(1), margin_x + self.width_half_dots] {
                if edge_x < img_w {
                    let p = (y * img_w + edge_x) * 4;
                    rgba[p] = 232;
                    rgba[p + 1] = 228;
                    rgba[p + 2] = 218;
                }
            }
        }

        // Draw pin-dot ink strikes (dark indigo-charcoal Star ribbon color)
        for y in 0..self.height_dots {
            for x in 0..self.width_half_dots {
                let ink = self.ink[y * self.width_half_dots + x];
                if ink == 0 {
                    continue;
                }
                let alpha = (ink as f32 / 255.0).clamp(0.0, 1.0);
                // Core dot occupies 2x2 pixels (x..x+2, y*2..y*2+2) with softer edge for authentic pin feel
                let px = margin_x + x;
                let py = margin_y + y * 2;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let tx = px + dx;
                        let ty = py + dy;
                        if tx < img_w && ty < img_h {
                            let p = (ty * img_w + tx) * 4;
                            let weight = if dx == 0 && dy == 0 {
                                alpha
                            } else {
                                alpha * 0.62
                            };
                            // Blend toward Star purple-black ribbon ink (26, 28, 52)
                            rgba[p] = blend(rgba[p], 26, weight);
                            rgba[p + 1] = blend(rgba[p + 1], 28, weight);
                            rgba[p + 2] = blend(rgba[p + 2], 52, weight);
                        }
                    }
                }
            }
        }

        // Draw subtle dashed lines for cut/buzzer markers
        for marker in &self.markers {
            let py = margin_y + marker.y_dot * 2;
            if py < img_h {
                for x in (4..img_w.saturating_sub(4)).step_by(6) {
                    for dx in 0..3 {
                        let tx = x + dx;
                        if tx < img_w {
                            let p = (py * img_w + tx) * 4;
                            rgba[p] = 190;
                            rgba[p + 1] = 90;
                            rgba[p + 2] = 60;
                        }
                    }
                }
            }
        }

        (img_w, img_h, rgba)
    }
}

fn blend(bg: u8, fg: u8, alpha: f32) -> u8 {
    ((bg as f32) * (1.0 - alpha) + (fg as f32) * alpha)
        .round()
        .clamp(0.0, 255.0) as u8
}

/// Execute a compiled Star SP300 command stream on an authentic virtual dot-matrix printer.
pub fn simulate_commands(commands: &[Sp300Command], profile: &PrinterProfile) -> SimulatedPaper {
    let width_half_dots = (profile.columns_7x9 * 12).max(400);
    let mut paper = SimulatedPaper::new(width_half_dots);

    let mut font = FontKind::Font7x9HalfDot;
    let mut intl = profile.international_charset;
    let mut double_width = false;
    let mut double_height = false;
    let mut emphasized = false;
    let mut underline = false;
    let mut upperline = false;
    let mut highlighted = false;
    let mut inverted = false;
    let mut download_enabled = false;

    let mut line_spacing_dots: usize = 12; // 1/6 inch
    let mut defined_line_spacing_dots: usize = 12;
    let mut left_margin_cols: usize = 0;
    let mut custom_glyphs: HashMap<u8, DownloadCharPayload> = HashMap::new();

    let mut cursor_x: usize = 0;
    let mut cursor_y: usize = 8; // Top margin
    let mut line_had_double_height = false;

    for cmd in commands {
        match cmd {
            Sp300Command::Initialize | Sp300Command::CancelAndInit => {
                font = FontKind::Font7x9HalfDot;
                double_width = false;
                double_height = false;
                emphasized = false;
                underline = false;
                upperline = false;
                highlighted = false;
                inverted = false;
                download_enabled = false;
                line_spacing_dots = 12;
                defined_line_spacing_dots = 12;
                left_margin_cols = 0;
                cursor_x = 0;
            }
            Sp300Command::SelectInternational(cs) => intl = *cs,
            Sp300Command::SelectFont(f) => font = *f,
            Sp300Command::SetDoubleWidth(on) => double_width = *on,
            Sp300Command::SetDoubleHeight(on) => double_height = *on,
            Sp300Command::SetEmphasized(on) => emphasized = *on,
            Sp300Command::SetUnderline(on) => {
                underline = *on;
                if *on {
                    highlighted = false;
                }
            }
            Sp300Command::SetUpperline(on) => {
                upperline = *on;
                if *on {
                    highlighted = false;
                }
            }
            Sp300Command::SetHighlighted(on) => {
                highlighted = *on;
                if *on {
                    underline = false;
                    upperline = false;
                    inverted = false;
                }
            }
            Sp300Command::SetInverted(on) => {
                inverted = *on;
                if *on {
                    highlighted = false;
                    double_height = false;
                }
            }
            Sp300Command::SetLineSpacingOneSixth => line_spacing_dots = 12,
            Sp300Command::SetLineSpacingOneEighth => line_spacing_dots = 9,
            Sp300Command::SetLineSpacingOneTwelfth => line_spacing_dots = 6,
            Sp300Command::SetLineSpacing7Of72 => line_spacing_dots = 7,
            Sp300Command::DefineLineSpacingN72(n) => defined_line_spacing_dots = (*n).min(85) as usize,
            Sp300Command::ApplyDefinedLineSpacing => line_spacing_dots = defined_line_spacing_dots,
            Sp300Command::SetLineSpacingN216(n) => line_spacing_dots = ((*n as usize) / 3).max(1),
            Sp300Command::SetLineSpacingN144(n) => line_spacing_dots = ((*n as usize) / 2).max(1),
            Sp300Command::OneTimeFeedN72(n) => {
                cursor_y += (*n as usize).max(1);
                cursor_x = left_margin_cols * font.cell_half_dots();
                paper.ensure_height(cursor_y + 12);
            }
            Sp300Command::SetLeftMargin(n) => {
                left_margin_cols = *n as usize;
                if cursor_x < left_margin_cols * font.cell_half_dots() {
                    cursor_x = left_margin_cols * font.cell_half_dots();
                }
            }
            Sp300Command::LineFeed | Sp300Command::CarriageReturn => {
                let advance = if line_had_double_height {
                    line_spacing_dots.max(18)
                } else {
                    line_spacing_dots.max(8)
                };
                cursor_y += advance;
                cursor_x = left_margin_cols * font.cell_half_dots();
                line_had_double_height = false;
                paper.ensure_height(cursor_y + 12);
            }
            Sp300Command::FeedLines(n) => {
                cursor_y += (*n as usize) * line_spacing_dots.max(8);
                cursor_x = left_margin_cols * font.cell_half_dots();
                line_had_double_height = false;
                paper.ensure_height(cursor_y + 12);
            }
            Sp300Command::FormFeed => {
                paper.markers.push(PaperEventMarker {
                    y_dot: cursor_y,
                    label_nl: "Paginadoorvoer (<FF>)".into(),
                });
                cursor_y += 24;
                cursor_x = 0;
                paper.ensure_height(cursor_y + 12);
            }
            Sp300Command::DefineDownloadChars { first, chars, .. } => {
                for (offset, payload) in chars.iter().enumerate() {
                    let code = first.saturating_add(offset as u8);
                    custom_glyphs.insert(code, payload.clone());
                }
            }
            Sp300Command::SetDownloadCharsetEnabled(on) => download_enabled = *on,
            Sp300Command::BitImageSingleDensity(data) => {
                // Single density: each column is 2 half-dots wide
                for &col_byte in data {
                    for bit in 0..8 {
                        if (col_byte & (1 << (7 - bit))) != 0 {
                            paper.strike(cursor_x, cursor_y + bit, 210);
                        }
                    }
                    cursor_x += 2;
                }
            }
            Sp300Command::BitImageDoubleDensity(data) => {
                // Double density: each column is 1 half-dot wide
                for &col_byte in data {
                    for bit in 0..8 {
                        if (col_byte & (1 << (7 - bit))) != 0 {
                            paper.strike(cursor_x, cursor_y + bit, 200);
                        }
                    }
                    cursor_x += 1;
                }
            }
            Sp300Command::SoundBuzzer => {
                paper.markers.push(PaperEventMarker {
                    y_dot: cursor_y,
                    label_nl: "Zoemer / pieptoon (<RS>)".into(),
                });
            }
            Sp300Command::AutoCut { partial } => {
                paper.markers.push(PaperEventMarker {
                    y_dot: cursor_y,
                    label_nl: if *partial {
                        "Auto-cutter (gedeeltelijk)".into()
                    } else {
                        "Auto-cutter (volledig)".into()
                    },
                });
            }
            Sp300Command::DrivePeripheral1Deferred | Sp300Command::DrivePeripheral1Immediate => {
                paper.markers.push(PaperEventMarker {
                    y_dot: cursor_y,
                    label_nl: "Kassalade 1".into(),
                });
            }
            Sp300Command::DrivePeripheral2Immediate => {
                paper.markers.push(PaperEventMarker {
                    y_dot: cursor_y,
                    label_nl: "Kassalade 2".into(),
                });
            }
            Sp300Command::RawBytes(bytes) => {
                let cell_w = font.cell_half_dots() * if double_width { 2 } else { 1 };
                let x_scale = if double_width { 2 } else { 1 };
                let y_scale = if double_height && !inverted { 2 } else { 1 };
                if double_height && !inverted {
                    line_had_double_height = true;
                }

                // If inverted (<SI>), characters on the line are printed upside-down
                let byte_iter: Vec<u8> = if inverted {
                    bytes.iter().copied().rev().collect()
                } else {
                    bytes.clone()
                };

                for b in byte_iter {
                    if b == 0x09 {
                        // Horizontal tab: advance to next 8-char stop
                        let step = cell_w * 8;
                        cursor_x = ((cursor_x / step) + 1) * step;
                        continue;
                    }

                    // Determine glyph column bitmap & step
                    let (glyph_cols, col_step_half_dots, y_offset_pin) =
                        if download_enabled && custom_glyphs.contains_key(&b) {
                            let payload = &custom_glyphs[&b];
                            let step = if payload.columns.len() >= 7 { 1 } else { 2 };
                            let y_off = if payload.m0 == 0x00 { 1 } else { 0 };
                            (payload.columns.clone(), step, y_off)
                        } else {
                            let ch = decode_byte(profile.codepage, intl, b);
                            (glyph_columns_msb_top(ch).to_vec(), 2, 0)
                        };

                    let glyph_rows = 8usize;
                    let total_h = (glyph_rows + 1) * y_scale;
                    let base_y = if double_height && !inverted {
                        // Manual p. 45 Note 4: vertically enlarged chars align at baseline
                        cursor_y.saturating_sub(8)
                    } else {
                        cursor_y
                    };

                    // Highlighted mode (ESC 4): invert ink inside character cell
                    if highlighted {
                        for dy in 0..total_h {
                            for dx in 0..cell_w {
                                paper.strike(cursor_x + dx, base_y + dy, 200);
                            }
                        }
                    }

                    let num_cols = glyph_cols.len();
                    for (ci, &col_byte) in glyph_cols.iter().enumerate() {
                        let draw_ci = if inverted { num_cols - 1 - ci } else { ci };
                        for row in 0..glyph_rows {
                            let draw_row = if inverted { glyph_rows - 1 - row } else { row };
                            let dot_on = (col_byte & (1 << (7 - row))) != 0;
                            let dx_base = draw_ci * col_step_half_dots * x_scale;
                            let dy_base = (draw_row + y_offset_pin) * y_scale;

                            if highlighted {
                                if dot_on {
                                    // Punch out white dot on dark highlight box
                                    for sy in 0..y_scale {
                                        for sx in 0..x_scale {
                                            let px = cursor_x + dx_base + sx;
                                            let py = base_y + dy_base + sy;
                                            if px < paper.width_half_dots && py < paper.height_dots
                                            {
                                                paper.ink[py * paper.width_half_dots + px] = 0;
                                            }
                                        }
                                    }
                                }
                            } else if dot_on {
                                let ink_val = if emphasized { 235 } else { 195 };
                                for sy in 0..y_scale {
                                    for sx in 0..x_scale {
                                        paper.strike(
                                            cursor_x + dx_base + sx,
                                            base_y + dy_base + sy,
                                            ink_val,
                                        );
                                        if emphasized {
                                            paper.strike(
                                                cursor_x + dx_base + sx + 1,
                                                base_y + dy_base + sy,
                                                160,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Underline (pin 9) and Upperline (pin 0)
                    if underline && !highlighted {
                        let uy = base_y + 8 * y_scale;
                        for dx in (0..cell_w).step_by(2) {
                            paper.strike(cursor_x + dx, uy, 200);
                        }
                    }
                    if upperline && !highlighted {
                        let uy = base_y.saturating_sub(1);
                        for dx in (0..cell_w).step_by(2) {
                            paper.strike(cursor_x + dx, uy, 200);
                        }
                    }

                    cursor_x += cell_w;
                }
            }
            _ => {}
        }
    }

    paper.ensure_height(cursor_y + 16);
    paper
}
