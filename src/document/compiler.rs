use crate::protocol::codepage::encode_text;
use crate::protocol::commands::{FontKind, Sp300Command, encode_stream};
use crate::protocol::graphics::{GraphicsDensity, ImageProcessOptions, rasterize_image};
use crate::protocol::math::render_math_to_image;

use super::model::{Document, DocumentBlock, PrinterAction, TextAlign, TextBlock};
use super::profile::{LineSpacing, PrinterProfile};
use super::rules::enforce_text_block_rules;

/// Output of compiling a `Document` for a given `PrinterProfile`.
#[derive(Debug, Clone)]
pub struct CompiledDocument {
    pub commands: Vec<Sp300Command>,
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
}

fn emit_line_spacing(cmds: &mut Vec<Sp300Command>, spacing: LineSpacing) {
    match spacing {
        LineSpacing::OneSixth => cmds.push(Sp300Command::SetLineSpacingOneSixth),
        LineSpacing::OneEighth => cmds.push(Sp300Command::SetLineSpacingOneEighth),
        LineSpacing::OneTwelfth => cmds.push(Sp300Command::SetLineSpacingOneTwelfth),
        LineSpacing::SevenSeventySeconds => cmds.push(Sp300Command::SetLineSpacing7Of72),
        LineSpacing::CustomN72(n) => {
            cmds.push(Sp300Command::DefineLineSpacingN72(n));
            cmds.push(Sp300Command::ApplyDefinedLineSpacing);
        }
    }
}

/// Word-wrap a single logical line into chunks of at most `max_cols` characters.
fn wrap_line(line: &str, max_cols: usize) -> Vec<String> {
    if max_cols == 0 {
        return vec![line.to_string()];
    }
    if line.is_empty() {
        return vec![String::new()];
    }
    let mut out = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;

    for word in line.split(' ') {
        let word_len = word.chars().count();
        if current_len == 0 {
            if word_len <= max_cols {
                current.push_str(word);
                current_len = word_len;
            } else {
                // Hard-break long word
                for ch in word.chars() {
                    if current_len >= max_cols {
                        out.push(std::mem::take(&mut current));
                        current_len = 0;
                    }
                    current.push(ch);
                    current_len += 1;
                }
            }
        } else if current_len + 1 + word_len <= max_cols {
            current.push(' ');
            current.push_str(word);
            current_len += 1 + word_len;
        } else {
            out.push(std::mem::take(&mut current));
            current_len = 0;
            if word_len <= max_cols {
                current.push_str(word);
                current_len = word_len;
            } else {
                for ch in word.chars() {
                    if current_len >= max_cols {
                        out.push(std::mem::take(&mut current));
                        current_len = 0;
                    }
                    current.push(ch);
                    current_len += 1;
                }
            }
        }
    }
    out.push(current);
    out
}

fn align_line(line: &str, max_cols: usize, align: TextAlign) -> String {
    let len = line.chars().count();
    if len >= max_cols {
        return line.to_string();
    }
    let pad = max_cols - len;
    match align {
        TextAlign::Left => line.to_string(),
        TextAlign::Center => format!("{}{}", " ".repeat(pad / 2), line),
        TextAlign::Right => format!("{}{}", " ".repeat(pad), line),
    }
}

fn emit_raster_image(
    commands: &mut Vec<Sp300Command>,
    dyn_img: &image::DynamicImage,
    opts: &ImageProcessOptions,
    profile: &PrinterProfile,
    active_line_spacing: LineSpacing,
    has_printed_anything: &mut bool,
) {
    let raster = rasterize_image(dyn_img, opts);
    let use_uni = opts.unidirectional || profile.unidirectional_for_graphics;

    // Manual p. 44: feed minimum 1 line before multi-line graphics
    if raster.bands.len() >= 2 && !*has_printed_anything {
        commands.push(Sp300Command::LineFeed);
    }
    if use_uni {
        commands.push(Sp300Command::SetUnidirectional(true));
    }
    // 8/72-inch line feed so 8-dot graphics bands stitch seamlessly
    commands.push(Sp300Command::DefineLineSpacingN72(8));
    commands.push(Sp300Command::ApplyDefinedLineSpacing);

    for band in raster.bands {
        if !band.is_empty() {
            match raster.density {
                GraphicsDensity::Single => {
                    commands.push(Sp300Command::BitImageSingleDensity(band));
                }
                GraphicsDensity::Double => {
                    commands.push(Sp300Command::BitImageDoubleDensity(band));
                }
            }
        }
        commands.push(Sp300Command::LineFeed);
        *has_printed_anything = true;
    }

    // Restore active line spacing and bidirectional mode
    emit_line_spacing(commands, active_line_spacing);
    if use_uni {
        commands.push(Sp300Command::SetUnidirectional(false));
    }
}

/// Compile a `Document` into Star SP300 commands and raw wire bytes.
pub fn compile_document(doc: &Document, profile: &PrinterProfile) -> CompiledDocument {
    let mut commands = Vec::new();
    let mut warnings = Vec::new();

    // Initialize printer and configure global profile state
    commands.push(Sp300Command::Initialize);
    commands.push(Sp300Command::SelectInternational(
        profile.international_charset,
    ));
    let mut active_line_spacing = profile.default_line_spacing;
    emit_line_spacing(&mut commands, active_line_spacing);

    // Upload custom downloadable characters into printer RAM if defined
    if !doc.custom_chars.glyphs.is_empty() {
        commands.extend(doc.custom_chars.to_define_commands());
    }

    let mut left_margin: usize = 0;
    let mut right_margin: Option<usize> = None;
    let mut active_font = FontKind::Font7x9HalfDot;
    let mut has_printed_anything = false;

    for (block_idx, block) in doc.blocks.iter().enumerate() {
        match block {
            DocumentBlock::Text(tb) => {
                let mut tb: TextBlock = tb.clone();
                enforce_text_block_rules(&mut tb, None);

                // Select font at start of line if needed
                if tb.font != active_font {
                    commands.push(Sp300Command::SelectFont(tb.font));
                    active_font = tb.font;
                }

                // Manual p. 45 Note (5): Feed minimum 1 line before vertical expanded text
                if tb.style.double_height && !has_printed_anything {
                    commands.push(Sp300Command::LineFeed);
                }

                let max_font_cols = profile.max_columns_for_font(tb.font);
                let eff_right = right_margin
                    .map(|r| r.min(max_font_cols))
                    .unwrap_or(max_font_cols);
                let avail_cols = eff_right.saturating_sub(left_margin).max(2);
                let line_cols = if tb.style.double_width {
                    (avail_cols / 2).max(1)
                } else {
                    avail_cols
                };

                // Line-level inverted mode
                if tb.inverted {
                    commands.push(Sp300Command::SetInverted(true));
                }
                if tb.style.use_custom_charset {
                    commands.push(Sp300Command::SetDownloadCharsetEnabled(true));
                }
                if tb.style.double_width {
                    commands.push(Sp300Command::SetDoubleWidth(true));
                }
                if tb.style.double_height {
                    commands.push(Sp300Command::SetDoubleHeight(true));
                }
                if tb.style.emphasized {
                    commands.push(Sp300Command::SetEmphasized(true));
                }
                if tb.style.highlighted {
                    commands.push(Sp300Command::SetHighlighted(true));
                } else {
                    if tb.style.underline {
                        commands.push(Sp300Command::SetUnderline(true));
                    }
                    if tb.style.upperline {
                        commands.push(Sp300Command::SetUpperline(true));
                    }
                }

                for logical_line in tb.text.split('\n') {
                    for wrapped in wrap_line(logical_line, line_cols) {
                        let aligned = align_line(&wrapped, line_cols, tb.align);
                        let encoded =
                            encode_text(profile.codepage, profile.international_charset, &aligned);
                        for (ch, fb) in encoded.fallbacks {
                            warnings.push(format!(
                                "Blok {}: teken '{}' vertaald naar '{}'",
                                block_idx + 1,
                                ch,
                                fb
                            ));
                        }
                        if !encoded.bytes.is_empty() {
                            commands.push(Sp300Command::RawBytes(encoded.bytes));
                        }
                        commands.push(Sp300Command::LineFeed);
                        has_printed_anything = true;
                    }
                }

                // Reset styles cleanly at end of block
                if tb.style.highlighted {
                    commands.push(Sp300Command::SetHighlighted(false));
                } else {
                    if tb.style.upperline {
                        commands.push(Sp300Command::SetUpperline(false));
                    }
                    if tb.style.underline {
                        commands.push(Sp300Command::SetUnderline(false));
                    }
                }
                if tb.style.emphasized {
                    commands.push(Sp300Command::SetEmphasized(false));
                }
                if tb.style.double_height {
                    commands.push(Sp300Command::SetDoubleHeight(false));
                }
                if tb.style.double_width {
                    commands.push(Sp300Command::SetDoubleWidth(false));
                }
                if tb.style.use_custom_charset {
                    commands.push(Sp300Command::SetDownloadCharsetEnabled(false));
                }
                if tb.inverted {
                    commands.push(Sp300Command::SetInverted(false));
                }
            }

            DocumentBlock::KeyValue(kv) => {
                if kv.font != active_font {
                    commands.push(Sp300Command::SelectFont(kv.font));
                    active_font = kv.font;
                }
                let max_font_cols = profile.max_columns_for_font(kv.font);
                let eff_right = right_margin
                    .map(|r| r.min(max_font_cols))
                    .unwrap_or(max_font_cols);
                let avail_cols = eff_right.saturating_sub(left_margin).max(4);

                let left_len = kv.left.chars().count();
                let right_len = kv.right.chars().count();
                let line = if left_len + right_len + 1 <= avail_cols {
                    let gap = avail_cols - left_len - right_len;
                    let fill: String = std::iter::repeat_n(kv.fill_char, gap).collect();
                    format!("{}{}{}", kv.left, fill, kv.right)
                } else {
                    format!("{} {}", kv.left, kv.right)
                };

                if kv.emphasized {
                    commands.push(Sp300Command::SetEmphasized(true));
                }
                let encoded = encode_text(profile.codepage, profile.international_charset, &line);
                for (ch, fb) in encoded.fallbacks {
                    warnings.push(format!(
                        "Blok {}: teken '{}' vertaald naar '{}'",
                        block_idx + 1,
                        ch,
                        fb
                    ));
                }
                commands.push(Sp300Command::RawBytes(encoded.bytes));
                commands.push(Sp300Command::LineFeed);
                if kv.emphasized {
                    commands.push(Sp300Command::SetEmphasized(false));
                }
                has_printed_anything = true;
            }

            DocumentBlock::Image(img_block) => match img_block.decode_image() {
                Ok(dyn_img) => {
                    emit_raster_image(
                        &mut commands,
                        &dyn_img,
                        &img_block.options,
                        profile,
                        active_line_spacing,
                        &mut has_printed_anything,
                    );
                }
                Err(err) => {
                    warnings.push(format!(
                        "Blok {} (afbeelding '{}'): {}",
                        block_idx + 1,
                        img_block.name,
                        err
                    ));
                }
            },

            DocumentBlock::Math(math_block) => {
                match render_math_to_image(
                    math_block.syntax,
                    &math_block.formula,
                    math_block.display_mode,
                    math_block.dpi,
                ) {
                    Ok(dyn_img) => {
                        let mut opts = math_block.image_options.clone();
                        if math_block.auto_width {
                            let max_w = opts.density.max_width();
                            // Scale double-density natural width by 2x so aspect stays 1:1
                            let nat_w = match opts.density {
                                GraphicsDensity::Single => dyn_img.width(),
                                GraphicsDensity::Double => dyn_img.width().saturating_mul(2),
                            };
                            opts.width_dots = nat_w.clamp(16, max_w);
                        }
                        emit_raster_image(
                            &mut commands,
                            &dyn_img,
                            &opts,
                            profile,
                            active_line_spacing,
                            &mut has_printed_anything,
                        );
                    }
                    Err(err) => {
                        warnings.push(format!(
                            "Blok {} ({}): {}",
                            block_idx + 1,
                            math_block.syntax.label_nl(),
                            err
                        ));
                    }
                }
            }

            DocumentBlock::Divider(div) => {
                let max_font_cols = profile.max_columns_for_font(active_font);
                let eff_right = right_margin
                    .map(|r| r.min(max_font_cols))
                    .unwrap_or(max_font_cols);
                let avail_cols = eff_right.saturating_sub(left_margin).max(2);
                let line: String = std::iter::repeat_n(div.style.glyph_char(), avail_cols).collect();
                let encoded = encode_text(profile.codepage, profile.international_charset, &line);
                if div.emphasized {
                    commands.push(Sp300Command::SetEmphasized(true));
                }
                commands.push(Sp300Command::RawBytes(encoded.bytes));
                commands.push(Sp300Command::LineFeed);
                if div.emphasized {
                    commands.push(Sp300Command::SetEmphasized(false));
                }
                has_printed_anything = true;
            }

            DocumentBlock::Feed { lines } => {
                if *lines > 0 {
                    commands.push(Sp300Command::FeedLines(*lines));
                    has_printed_anything = true;
                }
            }

            DocumentBlock::LineSpacing { spacing } => {
                active_line_spacing = *spacing;
                emit_line_spacing(&mut commands, *spacing);
            }

            DocumentBlock::Margins { left, right } => {
                let max_cols = profile.max_columns_for_font(active_font) as u8;
                let r = (*right).clamp(2, max_cols);
                let l = (*left).min(r.saturating_sub(2));
                left_margin = l as usize;
                right_margin = Some(r as usize);
                commands.push(Sp300Command::SetLeftMargin(l));
                commands.push(Sp300Command::SetRightMargin(r));
            }

            DocumentBlock::Action { action } => match action {
                PrinterAction::Buzzer => commands.push(Sp300Command::SoundBuzzer),
                PrinterAction::AutoCut { partial } => {
                    if profile.has_auto_cutter {
                        commands.push(Sp300Command::AutoCut { partial: *partial });
                    } else {
                        warnings.push(format!(
                            "Blok {}: Auto-cutter is uitgeschakeld in printerinstellingen (overgeslagen).",
                            block_idx + 1
                        ));
                    }
                }
                PrinterAction::CashDrawer1 => {
                    if profile.has_cash_drawer {
                        commands.push(Sp300Command::DrivePeripheral1Deferred);
                    } else {
                        warnings.push(format!(
                            "Blok {}: Kassalade is uitgeschakeld in printerinstellingen (overgeslagen).",
                            block_idx + 1
                        ));
                    }
                }
                PrinterAction::CashDrawer2 => {
                    if profile.has_cash_drawer {
                        commands.push(Sp300Command::DrivePeripheral2Immediate);
                    } else {
                        warnings.push(format!(
                            "Blok {}: Kassalade is uitgeschakeld in printerinstellingen (overgeslagen).",
                            block_idx + 1
                        ));
                    }
                }
                PrinterAction::FormFeed => commands.push(Sp300Command::FormFeed),
            },
        }
    }

    // End-of-job tear-bar feed
    if profile.end_feed_lines > 0 {
        commands.push(Sp300Command::FeedLines(profile.end_feed_lines));
    }

    let bytes = encode_stream(&commands);
    CompiledDocument {
        commands,
        bytes,
        warnings,
    }
}
