use crate::protocol::codepage::encode_text;
use crate::protocol::commands::{FontKind, Sp300Command, encode_stream};
use crate::protocol::graphics::{
    DitherAlgorithm, GraphicsDensity, ImageProcessOptions, rasterize_image,
};
use crate::protocol::math::render_math_to_image;
use crate::puzzles::nonogram::{generate_nonogram_cached, render_nonogram_png};
use crate::puzzles::registry::{self, PuzzleRender};
use crate::puzzles::sudoku::{generate_sudoku_cached, render_sudoku_png};
use crate::puzzles::suguru::{generate_suguru_cached, render_suguru_png};

use super::markdown::compile_markdown;
use super::model::{Document, DocumentBlock, PrinterAction, PuzzleBlock, TextAlign, TextBlock};
use super::profile::{LineSpacing, PrinterProfile};
use super::rules::enforce_text_block_rules;

/// Output of compiling a `Document` for a given `PrinterProfile`.
#[derive(Debug, Clone)]
pub struct CompiledDocument {
    pub commands: Vec<Sp300Command>,
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
    /// Approximated physical paper length in centimeters based on SP300 feed commands (1/72" units).
    pub estimated_length_cm: f32,
}

/// Format an estimated paper length in Dutch: centimeters below 100 cm, meters from 1.00 m upward.
pub fn format_paper_length_nl(cm: f32) -> String {
    if cm >= 100.0 {
        let meters = cm / 100.0;
        format!("~{:.2} m", meters).replace('.', ",")
    } else {
        format!("~{:.1} cm", cm.max(0.0)).replace('.', ",")
    }
}

/// Estimate total printed paper length in cm directly from the SP300 command stream.
/// Uses exact 1/72-inch paper feed steps (1 inch = 2.54 cm).
pub fn estimate_paper_length_cm(commands: &[Sp300Command], profile: &PrinterProfile) -> f32 {
    let mut dots_72: f32 = 0.0;
    let mut line_spacing_72: f32 = profile.default_line_spacing.dots_72() as f32;
    let mut defined_spacing_72: f32 = 12.0;
    let mut double_height = false;
    let mut line_had_double_height = false;
    let mut page_length_lines: f32 = match profile.feed_mechanism {
        super::profile::FeedMechanism::Friction => 33.0,
        super::profile::FeedMechanism::Sprocket => 42.0,
    };

    for cmd in commands {
        match cmd {
            Sp300Command::Initialize | Sp300Command::CancelAndInit => {
                line_spacing_72 = 12.0;
                defined_spacing_72 = 12.0;
                double_height = false;
                line_had_double_height = false;
            }
            Sp300Command::SetDoubleHeight(on) => double_height = *on,
            Sp300Command::RawBytes(b) if !b.is_empty() && double_height => {
                line_had_double_height = true;
            }
            Sp300Command::SetLineSpacingOneSixth => line_spacing_72 = 12.0,
            Sp300Command::SetLineSpacingOneEighth => line_spacing_72 = 9.0,
            Sp300Command::SetLineSpacingOneTwelfth => line_spacing_72 = 6.0,
            Sp300Command::SetLineSpacing7Of72 => line_spacing_72 = 7.0,
            Sp300Command::DefineLineSpacingN72(n) => defined_spacing_72 = (*n).min(85) as f32,
            Sp300Command::ApplyDefinedLineSpacing => line_spacing_72 = defined_spacing_72,
            Sp300Command::SetLineSpacingN216(n) => line_spacing_72 = (*n as f32) / 3.0,
            Sp300Command::SetLineSpacingN144(n) => line_spacing_72 = (*n as f32) / 2.0,
            Sp300Command::OneTimeFeedN72(n) => dots_72 += (*n).max(1) as f32,
            Sp300Command::LineFeed | Sp300Command::CarriageReturn => {
                let adv = if line_had_double_height {
                    line_spacing_72.max(18.0)
                } else {
                    line_spacing_72.max(8.0)
                };
                dots_72 += adv;
                line_had_double_height = false;
            }
            Sp300Command::FeedLines(n) => {
                dots_72 += (*n as f32) * line_spacing_72.max(8.0);
                line_had_double_height = false;
            }
            Sp300Command::SetPageLengthLines(n) => page_length_lines = (*n).max(1) as f32,
            Sp300Command::SetPageLengthInches(n) => {
                page_length_lines = ((*n).max(1) as f32 * 72.0) / line_spacing_72.max(1.0);
            }
            Sp300Command::FormFeed => {
                dots_72 += page_length_lines * line_spacing_72.max(8.0);
            }
            _ => {}
        }
    }

    (dots_72 / 72.0) * 2.54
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

/// Compile a `Document` for real printing (`is_preview = false`).
pub fn compile_document(doc: &Document, profile: &PrinterProfile) -> CompiledDocument {
    compile_document_with_mode(doc, profile, false)
}

/// Compile a `Document` into Star SP300 commands and raw wire bytes.
/// When `is_preview` is `true`, blocks with `hide_in_preview` render a spoiler-free placeholder.
pub fn compile_document_with_mode(
    doc: &Document,
    profile: &PrinterProfile,
    is_preview: bool,
) -> CompiledDocument {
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

                if kv.use_custom_charset {
                    commands.push(Sp300Command::SetDownloadCharsetEnabled(true));
                }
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
                if kv.use_custom_charset {
                    commands.push(Sp300Command::SetDownloadCharsetEnabled(false));
                }
                has_printed_anything = true;
            }

            DocumentBlock::Markdown(md) => {
                compile_markdown(
                    &md.source,
                    md.font,
                    profile,
                    &mut active_font,
                    &mut commands,
                    &mut warnings,
                    block_idx,
                    &mut has_printed_anything,
                );
            }

            DocumentBlock::Wikipedia(wb) => {
                if wb.fetched_markdown.trim().is_empty() {
                    let msg = format!(
                        "[Wikipedia: klik 'Ophalen' voor '{}']",
                        wb.query.trim()
                    );
                    let enc = encode_text(profile.codepage, profile.international_charset, &msg);
                    commands.push(Sp300Command::RawBytes(enc.bytes));
                    commands.push(Sp300Command::LineFeed);
                    has_printed_anything = true;
                } else {
                    let mut full_md = format!("# {}\n---\n{}", wb.fetched_title, wb.fetched_markdown);
                    if wb.include_source_footer && !wb.fetched_url.is_empty() {
                        full_md.push_str(&format!("\n---\nBron: {}", wb.fetched_url));
                    }
                    compile_markdown(
                        &full_md,
                        wb.font,
                        profile,
                        &mut active_font,
                        &mut commands,
                        &mut warnings,
                        block_idx,
                        &mut has_printed_anything,
                    );
                }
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

            DocumentBlock::Puzzle(pb) => {
                compile_puzzle_block(
                    &mut commands,
                    profile,
                    is_preview,
                    pb,
                    &mut active_font,
                    active_line_spacing,
                    &mut has_printed_anything,
                );
            }

            DocumentBlock::Sudoku(sb) => {
                let max_c = profile.max_columns_for_font(FontKind::Font7x9HalfDot);

                if sb.show_header_text {
                    let header = if sb.title.trim().is_empty() {
                        "SUDOKU".to_string()
                    } else {
                        sb.title.trim().to_string()
                    };
                    if active_font != FontKind::Font7x9HalfDot {
                        commands.push(Sp300Command::SelectFont(FontKind::Font7x9HalfDot));
                        active_font = FontKind::Font7x9HalfDot;
                    }
                    let dw_cols = (max_c / 2).max(1);
                    let aligned_header = align_line(&header, dw_cols, TextAlign::Center);
                    commands.push(Sp300Command::SetDoubleWidth(true));
                    commands.push(Sp300Command::SetEmphasized(true));
                    let enc_h = encode_text(
                        profile.codepage,
                        profile.international_charset,
                        &aligned_header,
                    );
                    commands.push(Sp300Command::RawBytes(enc_h.bytes));
                    commands.push(Sp300Command::LineFeed);
                    commands.push(Sp300Command::SetEmphasized(false));
                    commands.push(Sp300Command::SetDoubleWidth(false));
                }

                if is_preview && sb.hide_in_preview {
                    // Spoiler-free placeholder in WYSIWYG preview
                    let info = format!(
                        "{} | seed #{}",
                        sb.difficulty.label_nl(),
                        sb.seed % 1_000_000
                    );
                    let box_line = "-".repeat(max_c.min(28));
                    for line in [
                        box_line.as_str(),
                        "[ SUDOKU VERBORGEN ]",
                        "(wordt wel echt geprint)",
                        info.as_str(),
                        box_line.as_str(),
                    ] {
                        let aligned = align_line(line, max_c, TextAlign::Center);
                        let enc =
                            encode_text(profile.codepage, profile.international_charset, &aligned);
                        commands.push(Sp300Command::RawBytes(enc.bytes));
                        commands.push(Sp300Command::LineFeed);
                    }
                    has_printed_anything = true;
                } else {
                    let puzzle = generate_sudoku_cached(sb.difficulty, sb.seed);
                    let sub_cols = profile.max_columns_for_font(FontKind::Font5x9TwoPulse);

                    if sb.show_header_text {
                        commands.push(Sp300Command::SelectFont(FontKind::Font5x9TwoPulse));
                        active_font = FontKind::Font5x9TwoPulse;
                        let sub = format!(
                            "{} | {} cijfers | #{}",
                            puzzle.difficulty.label_nl(),
                            puzzle.clue_count,
                            puzzle.seed % 1_000_000
                        );
                        let enc_sub = encode_text(
                            profile.codepage,
                            profile.international_charset,
                            &align_line(&sub, sub_cols, TextAlign::Center),
                        );
                        commands.push(Sp300Command::RawBytes(enc_sub.bytes));
                        commands.push(Sp300Command::LineFeed);
                    }

                    // Puzzle grid
                    let puzzle_png = render_sudoku_png(&puzzle.puzzle, 19);
                    if let Ok(dyn_img) = image::load_from_memory(&puzzle_png) {
                        let opts = ImageProcessOptions {
                            density: GraphicsDensity::Single,
                            dither: DitherAlgorithm::Threshold,
                            width_dots: 189,
                            brightness: 0,
                            contrast: 0,
                            threshold: 128,
                            invert: false,
                            align: TextAlign::Center,
                            unidirectional: true,
                        };
                        emit_raster_image(
                            &mut commands,
                            &dyn_img,
                            &opts,
                            profile,
                            active_line_spacing,
                            &mut has_printed_anything,
                        );
                    }

                    // Optional solution section
                    if sb.include_solution {
                        commands.push(Sp300Command::FeedLines(2));
                        if sb.show_header_text {
                            if active_font != FontKind::Font5x9TwoPulse {
                                commands.push(Sp300Command::SelectFont(FontKind::Font5x9TwoPulse));
                                active_font = FontKind::Font5x9TwoPulse;
                            }
                            let sep = "-".repeat(sub_cols);
                            let enc_sep = encode_text(
                                profile.codepage,
                                profile.international_charset,
                                &sep,
                            );
                            commands.push(Sp300Command::RawBytes(enc_sep.bytes));
                            commands.push(Sp300Command::LineFeed);

                            let enc_lbl = encode_text(
                                profile.codepage,
                                profile.international_charset,
                                &align_line("OPLOSSING", sub_cols, TextAlign::Center),
                            );
                            commands.push(Sp300Command::SetEmphasized(true));
                            commands.push(Sp300Command::RawBytes(enc_lbl.bytes));
                            commands.push(Sp300Command::LineFeed);
                            commands.push(Sp300Command::SetEmphasized(false));
                        }

                        let sol_png = render_sudoku_png(&puzzle.solution, 13);
                        if let Ok(dyn_img) = image::load_from_memory(&sol_png) {
                            let opts = ImageProcessOptions {
                                density: GraphicsDensity::Single,
                                dither: DitherAlgorithm::Threshold,
                                width_dots: 135,
                                brightness: 0,
                                contrast: 0,
                                threshold: 128,
                                invert: false,
                                align: TextAlign::Center,
                                unidirectional: true,
                            };
                            emit_raster_image(
                                &mut commands,
                                &dyn_img,
                                &opts,
                                profile,
                                active_line_spacing,
                                &mut has_printed_anything,
                            );
                        }
                    }
                }
            }

            DocumentBlock::Suguru(sg) => {
                let max_c = profile.max_columns_for_font(FontKind::Font7x9HalfDot);
                let sub_cols = profile.max_columns_for_font(FontKind::Font5x9TwoPulse);

                if sg.show_header_text {
                    let header = if sg.title.trim().is_empty() {
                        "SUGURU".to_string()
                    } else {
                        sg.title.trim().to_string()
                    };
                    if active_font != FontKind::Font7x9HalfDot {
                        commands.push(Sp300Command::SelectFont(FontKind::Font7x9HalfDot));
                        active_font = FontKind::Font7x9HalfDot;
                    }
                    let dw_cols = (max_c / 2).max(1);
                    commands.push(Sp300Command::SetDoubleWidth(true));
                    commands.push(Sp300Command::SetEmphasized(true));
                    let enc_h = encode_text(
                        profile.codepage,
                        profile.international_charset,
                        &align_line(&header, dw_cols, TextAlign::Center),
                    );
                    commands.push(Sp300Command::RawBytes(enc_h.bytes));
                    commands.push(Sp300Command::LineFeed);
                    commands.push(Sp300Command::SetEmphasized(false));
                    commands.push(Sp300Command::SetDoubleWidth(false));
                }

                if is_preview && sg.hide_in_preview {
                    let info = format!(
                        "{0}x{0} | {1} | #{2}",
                        sg.size,
                        sg.difficulty.label_nl(),
                        sg.seed % 1_000_000
                    );
                    let box_line = "-".repeat(max_c.min(28));
                    for line in [
                        box_line.as_str(),
                        "[ SUGURU VERBORGEN ]",
                        "(wordt wel echt geprint)",
                        info.as_str(),
                        box_line.as_str(),
                    ] {
                        let enc = encode_text(
                            profile.codepage,
                            profile.international_charset,
                            &align_line(line, max_c, TextAlign::Center),
                        );
                        commands.push(Sp300Command::RawBytes(enc.bytes));
                        commands.push(Sp300Command::LineFeed);
                    }
                    has_printed_anything = true;
                } else {
                    let puzzle = generate_suguru_cached(sg.size, sg.difficulty, sg.seed);
                    if sg.show_header_text {
                        commands.push(Sp300Command::SelectFont(FontKind::Font5x9TwoPulse));
                        active_font = FontKind::Font5x9TwoPulse;
                        let sub = format!(
                            "{0}x{0} | {1} | #{2}",
                            puzzle.size,
                            puzzle.difficulty.label_nl(),
                            puzzle.seed % 1_000_000
                        );
                        let enc_sub = encode_text(
                            profile.codepage,
                            profile.international_charset,
                            &align_line(&sub, sub_cols, TextAlign::Center),
                        );
                        commands.push(Sp300Command::RawBytes(enc_sub.bytes));
                        commands.push(Sp300Command::LineFeed);
                    }

                    let cell_px = (182 / puzzle.size as u32).clamp(22, 34);
                    let png = render_suguru_png(&puzzle, false, cell_px);
                    if let Ok(dyn_img) = image::load_from_memory(&png) {
                        let w = dyn_img.width().min(192);
                        let opts = ImageProcessOptions {
                            density: GraphicsDensity::Single,
                            dither: DitherAlgorithm::Threshold,
                            width_dots: w,
                            brightness: 0,
                            contrast: 0,
                            threshold: 128,
                            invert: false,
                            align: TextAlign::Center,
                            unidirectional: true,
                        };
                        emit_raster_image(
                            &mut commands,
                            &dyn_img,
                            &opts,
                            profile,
                            active_line_spacing,
                            &mut has_printed_anything,
                        );
                    }

                    if sg.include_solution {
                        commands.push(Sp300Command::FeedLines(2));
                        let sol_cell = (130 / puzzle.size as u32).clamp(16, 24);
                        let sol_png = render_suguru_png(&puzzle, true, sol_cell);
                        if let Ok(dyn_img) = image::load_from_memory(&sol_png) {
                            let w = dyn_img.width().min(140);
                            let opts = ImageProcessOptions {
                                density: GraphicsDensity::Single,
                                dither: DitherAlgorithm::Threshold,
                                width_dots: w,
                                brightness: 0,
                                contrast: 0,
                                threshold: 128,
                                invert: false,
                                align: TextAlign::Center,
                                unidirectional: true,
                            };
                            emit_raster_image(
                                &mut commands,
                                &dyn_img,
                                &opts,
                                profile,
                                active_line_spacing,
                                &mut has_printed_anything,
                            );
                        }
                    }
                }
            }

            DocumentBlock::Nonogram(ng) => {
                let max_c = profile.max_columns_for_font(FontKind::Font7x9HalfDot);
                let sub_cols = profile.max_columns_for_font(FontKind::Font5x9TwoPulse);

                if ng.show_header_text {
                    let header = if ng.title.trim().is_empty() {
                        "NONOGRAM".to_string()
                    } else {
                        ng.title.trim().to_string()
                    };
                    if active_font != FontKind::Font7x9HalfDot {
                        commands.push(Sp300Command::SelectFont(FontKind::Font7x9HalfDot));
                        active_font = FontKind::Font7x9HalfDot;
                    }
                    let dw_cols = (max_c / 2).max(1);
                    commands.push(Sp300Command::SetDoubleWidth(true));
                    commands.push(Sp300Command::SetEmphasized(true));
                    let enc_h = encode_text(
                        profile.codepage,
                        profile.international_charset,
                        &align_line(&header, dw_cols, TextAlign::Center),
                    );
                    commands.push(Sp300Command::RawBytes(enc_h.bytes));
                    commands.push(Sp300Command::LineFeed);
                    commands.push(Sp300Command::SetEmphasized(false));
                    commands.push(Sp300Command::SetDoubleWidth(false));
                }

                if is_preview && ng.hide_in_preview {
                    let info = format!("{0}x{0} | #{1}", ng.size, ng.seed % 1_000_000);
                    let box_line = "-".repeat(max_c.min(28));
                    for line in [
                        box_line.as_str(),
                        "[ NONOGRAM VERBORGEN ]",
                        "(wordt wel echt geprint)",
                        info.as_str(),
                        box_line.as_str(),
                    ] {
                        let enc = encode_text(
                            profile.codepage,
                            profile.international_charset,
                            &align_line(line, max_c, TextAlign::Center),
                        );
                        commands.push(Sp300Command::RawBytes(enc.bytes));
                        commands.push(Sp300Command::LineFeed);
                    }
                    has_printed_anything = true;
                } else {
                    let puzzle = generate_nonogram_cached(ng.size, ng.seed);
                    if ng.show_header_text {
                        commands.push(Sp300Command::SelectFont(FontKind::Font5x9TwoPulse));
                        active_font = FontKind::Font5x9TwoPulse;
                        let sub = format!("{0}x{0} | #{1}", puzzle.size, puzzle.seed % 1_000_000);
                        let enc_sub = encode_text(
                            profile.codepage,
                            profile.international_charset,
                            &align_line(&sub, sub_cols, TextAlign::Center),
                        );
                        commands.push(Sp300Command::RawBytes(enc_sub.bytes));
                        commands.push(Sp300Command::LineFeed);
                    }

                    let cell_px = if puzzle.size <= 5 {
                        20
                    } else if puzzle.size <= 8 {
                        15
                    } else {
                        13
                    };
                    let png = render_nonogram_png(&puzzle, false, cell_px);
                    if let Ok(dyn_img) = image::load_from_memory(&png) {
                        let w = dyn_img.width().min(196);
                        let opts = ImageProcessOptions {
                            density: GraphicsDensity::Single,
                            dither: DitherAlgorithm::Threshold,
                            width_dots: w,
                            brightness: 0,
                            contrast: 0,
                            threshold: 128,
                            invert: false,
                            align: TextAlign::Center,
                            unidirectional: true,
                        };
                        emit_raster_image(
                            &mut commands,
                            &dyn_img,
                            &opts,
                            profile,
                            active_line_spacing,
                            &mut has_printed_anything,
                        );
                    }

                    if ng.include_solution {
                        commands.push(Sp300Command::FeedLines(2));
                        let sol_png = render_nonogram_png(&puzzle, true, 10);
                        if let Ok(dyn_img) = image::load_from_memory(&sol_png) {
                            let w = dyn_img.width().min(150);
                            let opts = ImageProcessOptions {
                                density: GraphicsDensity::Single,
                                dither: DitherAlgorithm::Threshold,
                                width_dots: w,
                                brightness: 0,
                                contrast: 0,
                                threshold: 128,
                                invert: false,
                                align: TextAlign::Center,
                                unidirectional: true,
                            };
                            emit_raster_image(
                                &mut commands,
                                &dyn_img,
                                &opts,
                                profile,
                                active_line_spacing,
                                &mut has_printed_anything,
                            );
                        }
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

    let estimated_length_cm = estimate_paper_length_cm(&commands, profile);
    let bytes = encode_stream(&commands);
    CompiledDocument {
        commands,
        bytes,
        warnings,
        estimated_length_cm,
    }
}

/// Compile a unified `Puzzle` block via the puzzle registry: optional header,
/// spoiler-free preview placeholder, the puzzle itself (bitmap or text) and an
/// optional solution section.
fn compile_puzzle_block(
    commands: &mut Vec<Sp300Command>,
    profile: &PrinterProfile,
    is_preview: bool,
    pb: &PuzzleBlock,
    active_font: &mut FontKind,
    active_line_spacing: LineSpacing,
    has_printed_anything: &mut bool,
) {
    let def = registry::def_for(pb.kind);
    let max_c = profile.max_columns_for_font(FontKind::Font7x9HalfDot);
    let sub_cols = profile.max_columns_for_font(FontKind::Font5x9TwoPulse);
    let header = def.label().to_uppercase();

    if pb.show_header_text {
        if *active_font != FontKind::Font7x9HalfDot {
            commands.push(Sp300Command::SelectFont(FontKind::Font7x9HalfDot));
            *active_font = FontKind::Font7x9HalfDot;
        }
        let dw_cols = (max_c / 2).max(1);
        let aligned_header = align_line(&header, dw_cols, TextAlign::Center);
        commands.push(Sp300Command::SetDoubleWidth(true));
        commands.push(Sp300Command::SetEmphasized(true));
        let enc_h = encode_text(
            profile.codepage,
            profile.international_charset,
            &aligned_header,
        );
        commands.push(Sp300Command::RawBytes(enc_h.bytes));
        commands.push(Sp300Command::LineFeed);
        commands.push(Sp300Command::SetEmphasized(false));
        commands.push(Sp300Command::SetDoubleWidth(false));
    }

    let size = pb.effective_size();
    let puzzle_doc = registry::generate_with(pb.kind, size, pb.difficulty, pb.seed, &pb.custom_words);
    let meta = registry::meta(pb.kind, &puzzle_doc);

    if is_preview && pb.hide_in_preview {
        // Spoiler-free placeholder in WYSIWYG preview
        let box_line = "-".repeat(max_c.min(28));
        for line in [
            box_line.as_str(),
            &format!("[ {} VERBORGEN ]", header),
            "(wordt wel echt geprint)",
            meta.subtitle.as_str(),
            box_line.as_str(),
        ] {
            let aligned = align_line(line, max_c, TextAlign::Center);
            let enc = encode_text(profile.codepage, profile.international_charset, &aligned);
            commands.push(Sp300Command::RawBytes(enc.bytes));
            commands.push(Sp300Command::LineFeed);
        }
        *has_printed_anything = true;
        return;
    }

    if pb.show_header_text {
        if *active_font != FontKind::Font5x9TwoPulse {
            commands.push(Sp300Command::SelectFont(FontKind::Font5x9TwoPulse));
            *active_font = FontKind::Font5x9TwoPulse;
        }
        let enc_sub = encode_text(
            profile.codepage,
            profile.international_charset,
            &align_line(&meta.subtitle, sub_cols, TextAlign::Center),
        );
        commands.push(Sp300Command::RawBytes(enc_sub.bytes));
        commands.push(Sp300Command::LineFeed);
    }

    let render = registry::render(pb.kind, &puzzle_doc, false);
    emit_puzzle_render(
        commands,
        render,
        active_font,
        profile,
        active_line_spacing,
        sub_cols,
        has_printed_anything,
    );

    if pb.print_rules {
        commands.push(Sp300Command::FeedLines(1));
        if *active_font != FontKind::Font5x9TwoPulse {
            commands.push(Sp300Command::SelectFont(FontKind::Font5x9TwoPulse));
            *active_font = FontKind::Font5x9TwoPulse;
        }
        let mut rule_lines = vec!["Regels:".to_string()];
        rule_lines.extend(def.rules().iter().map(|r| format!("- {r}")));
        for line in rule_lines {
            // Wrap to the printable width so long rules break onto multiple lines
            for wrapped in wrap_line(&line, sub_cols) {
                let enc = encode_text(
                    profile.codepage,
                    profile.international_charset,
                    &align_line(&wrapped, sub_cols, TextAlign::Left),
                );
                commands.push(Sp300Command::RawBytes(enc.bytes));
                commands.push(Sp300Command::LineFeed);
            }
        }
        *has_printed_anything = true;
    }

    if pb.include_solution {
        commands.push(Sp300Command::FeedLines(2));
        if pb.show_header_text {
            if *active_font != FontKind::Font5x9TwoPulse {
                commands.push(Sp300Command::SelectFont(FontKind::Font5x9TwoPulse));
                *active_font = FontKind::Font5x9TwoPulse;
            }
            let sep = "-".repeat(sub_cols);
            let enc_sep = encode_text(profile.codepage, profile.international_charset, &sep);
            commands.push(Sp300Command::RawBytes(enc_sep.bytes));
            commands.push(Sp300Command::LineFeed);
        }
        let sol_render = registry::render(pb.kind, &puzzle_doc, true);
        emit_puzzle_render(
            commands,
            sol_render,
            active_font,
            profile,
            active_line_spacing,
            sub_cols,
            has_printed_anything,
        );
    }
}

/// Emit one puzzle render (bitmap via ESC K/L, or plain text lines).
#[allow(clippy::too_many_arguments)]
fn emit_puzzle_render(
    commands: &mut Vec<Sp300Command>,
    render: PuzzleRender,
    active_font: &mut FontKind,
    profile: &PrinterProfile,
    active_line_spacing: LineSpacing,
    sub_cols: usize,
    has_printed_anything: &mut bool,
) {
    match render {
        PuzzleRender::Bitmap {
            png,
            width_dots,
            ..
        } => {
            if let Ok(dyn_img) = image::load_from_memory(&png) {
                let w = dyn_img.width().min(width_dots);
                let opts = ImageProcessOptions {
                    density: GraphicsDensity::Single,
                    dither: DitherAlgorithm::Threshold,
                    width_dots: w,
                    brightness: 0,
                    contrast: 0,
                    threshold: 128,
                    invert: false,
                    align: TextAlign::Center,
                    unidirectional: true,
                };
                emit_raster_image(
                    commands,
                    &dyn_img,
                    &opts,
                    profile,
                    active_line_spacing,
                    has_printed_anything,
                );
            }
        }
        PuzzleRender::Text { lines } => {
            if *active_font != FontKind::Font5x9TwoPulse {
                commands.push(Sp300Command::SelectFont(FontKind::Font5x9TwoPulse));
                *active_font = FontKind::Font5x9TwoPulse;
            }
            for line in lines {
                for wrapped in wrap_line(&line, sub_cols) {
                    let enc = encode_text(
                        profile.codepage,
                        profile.international_charset,
                        &align_line(&wrapped, sub_cols, TextAlign::Center),
                    );
                    commands.push(Sp300Command::RawBytes(enc.bytes));
                    commands.push(Sp300Command::LineFeed);
                }
            }
            *has_printed_anything = true;
        }
    }
}
