use eframe::egui;

use crate::document::model::{
    DividerBlock, DividerStyle, Document, DocumentBlock, KeyValueBlock, MarkdownBlock, MathBlock,
    NonogramBlock, PrinterAction, PuzzleBlock, SudokuBlock, SuguruBlock, TextAlign, TextBlock,
    WikipediaBlock,
};
use crate::puzzles::registry;
use crate::document::profile::{LineSpacing, PrinterProfile};
use crate::document::rules::{StyleToggle, conflict_hint_nl, enforce_text_block_rules};
use crate::protocol::commands::FontKind;
use crate::protocol::math::MathSyntax;
use crate::protocol::wikipedia::{fetch_random_wikipedia_title, fetch_wikipedia_article};
use crate::puzzles::sudoku::SudokuDifficulty;
use crate::puzzles::suguru::SuguruDifficulty;
use crate::ui::file_dialog::pick_open_file;

/// Result of rendering the Advanced block editor panel for one frame.
#[derive(Default)]
pub struct BlockEditorEvents {
    pub changed: bool,
    pub request_add_image: bool,
    pub request_symbol_picker_for_block: Option<usize>,
    pub request_puzzle_picker_for_block: Option<usize>,
}

/// Short single-line summary for the scannable block outline list.
fn block_summary(block: &DocumentBlock) -> String {
    match block {
        DocumentBlock::Text(tb) => {
            let first = tb.text.lines().next().unwrap_or("").trim();
            if first.is_empty() {
                "(leeg)".into()
            } else {
                truncate_chars(first, 28)
            }
        }
        DocumentBlock::KeyValue(kv) => {
            truncate_chars(&format!("{} | {}", kv.left.trim(), kv.right.trim()), 28)
        }
        DocumentBlock::Markdown(md) => truncate_chars(&md.name, 26),
        DocumentBlock::Wikipedia(wb) => {
            let label = if wb.fetched_title.is_empty() {
                &wb.query
            } else {
                &wb.fetched_title
            };
            format!("{}: {}", wb.lang, truncate_chars(label, 22))
        }
        DocumentBlock::Image(img) => truncate_chars(&img.name, 26),
        DocumentBlock::Math(mb) => {
            format!("{} — {}", mb.syntax.label_nl(), truncate_chars(mb.formula.trim(), 20))
        }
        DocumentBlock::Puzzle(pb) => {
            let mut s = format!("{} | #{}", pb.kind.label(), pb.seed % 1_000_000);
            if pb.hide_in_preview {
                s.push_str(" (verborgen)");
            }
            if pb.fixed_seed {
                s.push_str(" [vast]");
            }
            s
        }
        DocumentBlock::Sudoku(sb) => {
            let mut s = format!("{} | #{}", sb.difficulty.label_nl(), sb.seed % 1_000_000);
            if sb.hide_in_preview {
                s.push_str(" (verborgen)");
            }
            if sb.fixed_seed {
                s.push_str(" [vast]");
            }
            s
        }
        DocumentBlock::Suguru(sg) => {
            let mut s = format!(
                "{0}×{0} {1} | #{2}",
                sg.size,
                sg.difficulty.label_nl(),
                sg.seed % 1_000_000
            );
            if sg.hide_in_preview {
                s.push_str(" (verborgen)");
            }
            if sg.fixed_seed {
                s.push_str(" [vast]");
            }
            s
        }
        DocumentBlock::Nonogram(ng) => {
            let mut s = format!("{0}×{0} | #{1}", ng.size, ng.seed % 1_000_000);
            if ng.hide_in_preview {
                s.push_str(" (verborgen)");
            }
            if ng.fixed_seed {
                s.push_str(" [vast]");
            }
            s
        }
        DocumentBlock::Divider(d) => d.style.label_nl().into(),
        DocumentBlock::Feed { lines } => format!("{lines} lege regel(s)"),
        DocumentBlock::LineSpacing { spacing } => spacing.label_nl(),
        DocumentBlock::Margins { left, right } => format!("L:{left} R:{right}"),
        DocumentBlock::Action { action } => action.label_nl().into(),
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}…")
    } else {
        taken
    }
}

/// Render the accessible Master-Detail "Geavanceerd" block studio:
/// 1. Compact, scannable block outline on top
/// 2. Calm, spacious editor for ONLY the selected block below
pub fn show_block_editor(
    ui: &mut egui::Ui,
    doc: &mut Document,
    profile: &PrinterProfile,
    selected_block: &mut Option<usize>,
    puzzle_thumbs: &mut crate::ui::puzzle_picker::ThumbCache,
) -> BlockEditorEvents {
    let mut events = BlockEditorEvents::default();

    // Document title
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Titel:").strong());
        if ui
            .add(egui::TextEdit::singleline(&mut doc.title).desired_width(f32::INFINITY))
            .changed()
        {
            events.changed = true;
        }
    });

    ui.add_space(4.0);

    // Clean, progressive-disclosure Add Block toolbar
    ui.horizontal_wrapped(|ui| {
        if ui.button("+ Tekst").clicked() {
            doc.blocks.push(DocumentBlock::Text(TextBlock::default()));
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        if ui.button("+ Artikel").clicked() {
            doc.blocks
                .push(DocumentBlock::KeyValue(KeyValueBlock::default()));
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        if ui.button("+ Afbeelding").clicked() {
            events.request_add_image = true;
        }
        if ui.button("+ Formule").clicked() {
            doc.blocks.push(DocumentBlock::Math(MathBlock::with_syntax(
                profile.default_math_syntax,
            )));
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        if ui.button("+ Lijn").clicked() {
            doc.blocks
                .push(DocumentBlock::Divider(DividerBlock::default()));
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        if ui.button("+ Puzzel").clicked() {
            doc.blocks.push(DocumentBlock::Puzzle(PuzzleBlock::default()));
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        ui.menu_button("+ Meer ▾", |ui| {
            if ui.button("Wikipedia-artikel").clicked() {
                doc.blocks
                    .push(DocumentBlock::Wikipedia(WikipediaBlock::default()));
                *selected_block = Some(doc.blocks.len() - 1);
                events.changed = true;
                ui.close_menu();
            }
            if ui.button("Markdown / TXT blok").clicked() {
                doc.blocks
                    .push(DocumentBlock::Markdown(MarkdownBlock::default()));
                *selected_block = Some(doc.blocks.len() - 1);
                events.changed = true;
                ui.close_menu();
            }
            if ui.button("Markdown / TXT bestand importeren...").clicked() {
                if let Some(path) = pick_open_file(
                    "Markdown of tekstbestand importeren",
                    "Markdown / Tekst",
                    &["md", "markdown", "txt"],
                ) {
                    if let Ok(source) = std::fs::read_to_string(&path) {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "bestand.md".into());
                        doc.blocks.push(DocumentBlock::Markdown(MarkdownBlock {
                            name,
                            source,
                            font: FontKind::Font7x9HalfDot,
                        }));
                        *selected_block = Some(doc.blocks.len() - 1);
                        events.changed = true;
                    }
                }
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Witruimte (regels)").clicked() {
                doc.blocks.push(DocumentBlock::Feed { lines: 2 });
                *selected_block = Some(doc.blocks.len() - 1);
                events.changed = true;
                ui.close_menu();
            }
            if ui.button("Regelafstand").clicked() {
                doc.blocks.push(DocumentBlock::LineSpacing {
                    spacing: LineSpacing::OneSixth,
                });
                *selected_block = Some(doc.blocks.len() - 1);
                events.changed = true;
                ui.close_menu();
            }
            if ui.button("Marges instellen").clicked() {
                doc.blocks.push(DocumentBlock::Margins {
                    left: 0,
                    right: profile.columns_7x9 as u8,
                });
                *selected_block = Some(doc.blocks.len() - 1);
                events.changed = true;
                ui.close_menu();
            }
            if ui.button("Printeractie (zoemer / snijden)").clicked() {
                doc.blocks.push(DocumentBlock::Action {
                    action: PrinterAction::Buzzer,
                });
                *selected_block = Some(doc.blocks.len() - 1);
                events.changed = true;
                ui.close_menu();
            }
        });
    });

    ui.separator();

    // Ensure selection is valid
    if let Some(sel) = *selected_block {
        if sel >= doc.blocks.len() {
            *selected_block = doc.blocks.len().checked_sub(1);
        }
    } else if !doc.blocks.is_empty() {
        *selected_block = Some(0);
    }

    // Keyboard shortcut: Alt+Up / Alt+Down to reorder selected block
    let mut move_up: Option<usize> = None;
    let mut move_down: Option<usize> = None;
    let mut duplicate_idx: Option<usize> = None;
    let mut delete_idx: Option<usize> = None;

    if let Some(sel) = *selected_block {
        if ui.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::ArrowUp)) && sel > 0 {
            move_up = Some(sel);
        } else if ui.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::ArrowDown))
            && sel + 1 < doc.blocks.len()
        {
            move_down = Some(sel);
        }
    }

    // 1. MASTER: Compact scannable block outline
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(format!("Blokken ({})", doc.blocks.len())).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak("Alt+↑/↓ verplaatsen");
        });
    });

    let block_count = doc.blocks.len();
    egui::ScrollArea::vertical()
        .id_salt("block_outline_scroll")
        .max_height(210.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if doc.blocks.is_empty() {
                ui.weak("Nog geen blokken. Gebruik de knoppen hierboven om te beginnen.");
            }
            for idx in 0..block_count {
                let is_selected = *selected_block == Some(idx);
                let frame = egui::Frame::NONE
                    .fill(if is_selected {
                        ui.visuals().selection.bg_fill.linear_multiply(0.24)
                    } else if idx % 2 == 1 {
                        ui.visuals().faint_bg_color
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .stroke(if is_selected {
                        egui::Stroke::new(1.5_f32, ui.visuals().selection.bg_fill)
                    } else {
                        egui::Stroke::NONE
                    })
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(6, 4));

                ui.push_id(("outline_row", idx), |ui| {
                    frame.show(ui, |ui| {
                        // Row 1: Block number & type on left, action buttons on right (zero overlap)
                        ui.horizontal(|ui| {
                            let title = format!("#{} {}", idx + 1, doc.blocks[idx].title_nl());
                            if ui
                                .selectable_label(is_selected, egui::RichText::new(title).strong())
                                .clicked()
                            {
                                *selected_block = Some(idx);
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("×").on_hover_text("Verwijderen").clicked()
                                    {
                                        delete_idx = Some(idx);
                                    }
                                    if ui
                                        .small_button("Kopie")
                                        .on_hover_text("Dupliceren")
                                        .clicked()
                                    {
                                        duplicate_idx = Some(idx);
                                    }
                                    if ui
                                        .add_enabled(
                                            idx + 1 < block_count,
                                            egui::Button::new("↓").small(),
                                        )
                                        .on_hover_text("Omlaag verplaatsen (Alt+↓)")
                                        .clicked()
                                    {
                                        move_down = Some(idx);
                                    }
                                    if ui
                                        .add_enabled(idx > 0, egui::Button::new("↑").small())
                                        .on_hover_text("Omhoog verplaatsen (Alt+↑)")
                                        .clicked()
                                    {
                                        move_up = Some(idx);
                                    }
                                },
                            );
                        });

                        // Row 2: Truncated summary line on its own row so it never collides with buttons
                        let summary = block_summary(&doc.blocks[idx]);
                        if ui
                            .add(
                                egui::Label::new(egui::RichText::new(summary).small().weak())
                                    .truncate()
                                    .sense(egui::Sense::click()),
                            )
                            .clicked()
                        {
                            *selected_block = Some(idx);
                        }
                    });
                });
            }
        });

    // Apply list mutations safely before rendering Detail pane
    if let Some(i) = move_up {
        doc.blocks.swap(i, i - 1);
        *selected_block = Some(i - 1);
        events.changed = true;
    } else if let Some(i) = move_down {
        doc.blocks.swap(i, i + 1);
        *selected_block = Some(i + 1);
        events.changed = true;
    } else if let Some(i) = duplicate_idx {
        let cloned = doc.blocks[i].clone();
        doc.blocks.insert(i + 1, cloned);
        *selected_block = Some(i + 1);
        events.changed = true;
    } else if let Some(i) = delete_idx {
        doc.blocks.remove(i);
        *selected_block = if doc.blocks.is_empty() {
            None
        } else {
            Some(i.min(doc.blocks.len() - 1))
        };
        events.changed = true;
    }

    ui.separator();

    // 2. DETAIL: Calm, spacious editor for ONLY the selected block
    if let Some(idx) = *selected_block {
        if let Some(block) = doc.blocks.get_mut(idx) {
            ui.label(
                egui::RichText::new(format!("Bewerken: #{} — {}", idx + 1, block.title_nl()))
                    .strong(),
            );
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .id_salt("selected_block_detail_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.push_id(("block_detail", idx), |ui| {
                        egui::Frame::group(ui.style())
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| match block {
                                DocumentBlock::Text(tb) => {
                                    if edit_text_block(ui, idx, tb, &mut events) {
                                        events.changed = true;
                                    }
                                }
                                DocumentBlock::KeyValue(kv) => {
                                    ui.label("Linker kolom:");
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut kv.left)
                                                .desired_width(f32::INFINITY),
                                        )
                                        .changed()
                                    {
                                        events.changed = true;
                                    }
                                    ui.label("Rechter kolom:");
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut kv.right)
                                                .desired_width(f32::INFINITY),
                                        )
                                        .changed()
                                    {
                                        events.changed = true;
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label("Opvulteken:");
                                        for (label, ch) in [
                                            ("Spatie", ' '),
                                            ("Punt (.)", '.'),
                                            ("Streep (-)", '-'),
                                        ] {
                                            if ui
                                                .selectable_label(kv.fill_char == ch, label)
                                                .clicked()
                                            {
                                                kv.fill_char = ch;
                                                events.changed = true;
                                            }
                                        }
                                        if ui.checkbox(&mut kv.emphasized, "Vet").changed() {
                                            events.changed = true;
                                        }
                                        if ui
                                            .checkbox(
                                                &mut kv.use_custom_charset,
                                                "Eigen tekens (ESC %)",
                                            )
                                            .on_hover_text(
                                                "Gebruik uw eigen getekende tekens (bijv. '$' als €-teken) in deze artikelregel",
                                            )
                                            .changed()
                                        {
                                            events.changed = true;
                                        }
                                    });
                                }
                                DocumentBlock::Markdown(md) => {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(egui::RichText::new(&md.name).weak());
                                        if ui.small_button("Bestand laden (.md / .txt)...").clicked()
                                        {
                                            if let Some(path) = pick_open_file(
                                                "Markdown of tekstbestand laden",
                                                "Markdown / Tekst",
                                                &["md", "markdown", "txt"],
                                            ) {
                                                if let Ok(text) = std::fs::read_to_string(&path) {
                                                    md.source = text;
                                                    if let Some(n) = path.file_name() {
                                                        md.name = n.to_string_lossy().to_string();
                                                    }
                                                    events.changed = true;
                                                }
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Lettertype:");
                                        egui::ComboBox::from_id_salt(("md_font", idx))
                                            .selected_text(md.font.label_nl())
                                            .show_ui(ui, |ui| {
                                                for f in [
                                                    FontKind::Font7x9HalfDot,
                                                    FontKind::Font5x9TwoPulse,
                                                    FontKind::Font5x9ThreePulse,
                                                ] {
                                                    if ui
                                                        .selectable_value(
                                                            &mut md.font,
                                                            f,
                                                            f.label_nl(),
                                                        )
                                                        .changed()
                                                    {
                                                        events.changed = true;
                                                    }
                                                }
                                            });
                                    });
                                    ui.weak("Ondersteund: # koppen, **vet**, *cursief*, `code`, lijsten (-), citaten (>), ---.");
                                    if ui
                                        .add(
                                            egui::TextEdit::multiline(&mut md.source)
                                                .font(egui::TextStyle::Monospace)
                                                .desired_rows(8)
                                                .desired_width(f32::INFINITY),
                                        )
                                        .changed()
                                    {
                                        events.changed = true;
                                    }
                                }
                                DocumentBlock::Wikipedia(wb) => {
                                    if edit_wikipedia_block(ui, idx, wb) {
                                        events.changed = true;
                                    }
                                }
                                DocumentBlock::Image(img) => {
                                    ui.label(
                                        egui::RichText::new(format!("Bestand: {}", img.name))
                                            .weak(),
                                    );
                                    if edit_image_block_controls(ui, idx, img) {
                                        events.changed = true;
                                    }
                                }
                                DocumentBlock::Math(mb) => {
                                    if edit_math_block(ui, idx, mb) {
                                        events.changed = true;
                                    }
                                }
                                DocumentBlock::Puzzle(pb) => {
                                    if edit_puzzle_block(ui, idx, pb, puzzle_thumbs, &mut events) {
                                        events.changed = true;
                                    }
                                }
                                DocumentBlock::Sudoku(sb) => {
                                    if edit_sudoku_block(ui, sb) {
                                        events.changed = true;
                                    }
                                }
                                DocumentBlock::Suguru(sg) => {
                                    if edit_suguru_block(ui, sg) {
                                        events.changed = true;
                                    }
                                }
                                DocumentBlock::Nonogram(ng) => {
                                    if edit_nonogram_block(ui, ng) {
                                        events.changed = true;
                                    }
                                }
                                DocumentBlock::Divider(div) => {
                                    ui.horizontal(|ui| {
                                        ui.label("Stijl:");
                                        egui::ComboBox::from_id_salt(("div_style", idx))
                                            .selected_text(div.style.label_nl())
                                            .show_ui(ui, |ui| {
                                                for s in DividerStyle::ALL {
                                                    if ui
                                                        .selectable_value(
                                                            &mut div.style,
                                                            s,
                                                            s.label_nl(),
                                                        )
                                                        .changed()
                                                    {
                                                        events.changed = true;
                                                    }
                                                }
                                            });
                                        if ui.checkbox(&mut div.emphasized, "Vet").changed() {
                                            events.changed = true;
                                        }
                                    });
                                }
                                DocumentBlock::Feed { lines } => {
                                    ui.horizontal(|ui| {
                                        ui.label("Aantal lege regels:");
                                        if ui.add(egui::Slider::new(lines, 1..=20)).changed() {
                                            events.changed = true;
                                        }
                                    });
                                }
                                DocumentBlock::LineSpacing { spacing } => {
                                    ui.horizontal(|ui| {
                                        ui.label("Afstand:");
                                        egui::ComboBox::from_id_salt(("spacing", idx))
                                            .selected_text(spacing.label_nl())
                                            .show_ui(ui, |ui| {
                                                let presets = [
                                                    LineSpacing::OneSixth,
                                                    LineSpacing::OneEighth,
                                                    LineSpacing::OneTwelfth,
                                                    LineSpacing::SevenSeventySeconds,
                                                    LineSpacing::CustomN72(12),
                                                ];
                                                for p in presets {
                                                    let selected = std::mem::discriminant(spacing)
                                                        == std::mem::discriminant(&p);
                                                    if ui
                                                        .selectable_label(selected, p.label_nl())
                                                        .clicked()
                                                    {
                                                        *spacing = p;
                                                        events.changed = true;
                                                    }
                                                }
                                            });
                                        if let LineSpacing::CustomN72(n) = spacing {
                                            if ui
                                                .add(
                                                    egui::DragValue::new(n)
                                                        .range(1..=85)
                                                        .suffix("/72\""),
                                                )
                                                .changed()
                                            {
                                                events.changed = true;
                                            }
                                        }
                                    });
                                }
                                DocumentBlock::Margins { left, right } => {
                                    let max_c = profile.columns_7x9 as u8;
                                    ui.horizontal(|ui| {
                                        ui.label("Links:");
                                        if ui
                                            .add(
                                                egui::DragValue::new(left)
                                                    .range(0..=max_c.saturating_sub(2)),
                                            )
                                            .changed()
                                        {
                                            if *right < *left + 2 {
                                                *right = (*left + 2).min(max_c);
                                            }
                                            events.changed = true;
                                        }
                                        ui.label("Rechts:");
                                        if ui
                                            .add(egui::DragValue::new(right).range(2..=max_c))
                                            .changed()
                                        {
                                            if *left + 2 > *right {
                                                *left = right.saturating_sub(2);
                                            }
                                            events.changed = true;
                                        }
                                    });
                                }
                                DocumentBlock::Action { action } => {
                                    ui.horizontal(|ui| {
                                        ui.label("Actie:");
                                        egui::ComboBox::from_id_salt(("action", idx))
                                            .selected_text(action.label_nl())
                                            .show_ui(ui, |ui| {
                                                let choices = [
                                                    PrinterAction::Buzzer,
                                                    PrinterAction::FormFeed,
                                                    PrinterAction::AutoCut { partial: true },
                                                    PrinterAction::AutoCut { partial: false },
                                                    PrinterAction::CashDrawer1,
                                                    PrinterAction::CashDrawer2,
                                                ];
                                                for c in choices {
                                                    if ui
                                                        .selectable_value(
                                                            action,
                                                            c.clone(),
                                                            c.label_nl(),
                                                        )
                                                        .changed()
                                                    {
                                                        events.changed = true;
                                                    }
                                                }
                                            });
                                    });
                                }
                            });
                    });
                });
        }
    }

    events
}

fn edit_text_block(
    ui: &mut egui::Ui,
    idx: usize,
    tb: &mut TextBlock,
    events: &mut BlockEditorEvents,
) -> bool {
    let mut changed = false;

    let edit_resp = ui.add(
        egui::TextEdit::multiline(&mut tb.text)
            .desired_rows(4)
            .desired_width(f32::INFINITY)
            .hint_text("Typ hier uw tekst..."),
    );
    if edit_resp.changed() {
        changed = true;
    }

    ui.add_space(4.0);

    // Alignment & Symbol picker
    ui.horizontal_wrapped(|ui| {
        ui.label("Uitlijning:");
        for a in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
            if ui.selectable_label(tb.align == a, a.label_nl()).clicked() {
                tb.align = a;
                changed = true;
            }
        }
        if ui
            .small_button("Ω Symbolen")
            .on_hover_text("Speciale tekens of kaderlijnen invoegen")
            .clicked()
        {
            events.request_symbol_picker_for_block = Some(idx);
        }
    });

    // Font selector
    ui.horizontal(|ui| {
        ui.label("Lettertype:");
        egui::ComboBox::from_id_salt(("font", idx))
            .selected_text(tb.font.label_nl())
            .width(200.0)
            .show_ui(ui, |ui| {
                for f in [
                    FontKind::Font7x9HalfDot,
                    FontKind::Font5x9TwoPulse,
                    FontKind::Font5x9ThreePulse,
                ] {
                    if ui.selectable_value(&mut tb.font, f, f.label_nl()).changed() {
                        changed = true;
                    }
                }
            });
    });

    ui.add_space(2.0);
    ui.label(egui::RichText::new("Opmaak (SP300-stijlen):").strong());

    // Style checkboxes with SP300 hardware constraint enforcement & tooltips
    ui.horizontal_wrapped(|ui| {
        if ui.checkbox(&mut tb.style.emphasized, "Vet").changed() {
            changed = true;
        }
        if ui.checkbox(&mut tb.style.double_width, "2× Breed").changed() {
            changed = true;
        }

        let dh_hint = conflict_hint_nl(tb, StyleToggle::DoubleHeight);
        let dh_resp = ui.checkbox(&mut tb.style.double_height, "2× Hoog");
        if let Some(h) = dh_hint {
            dh_resp.clone().on_hover_text(h);
        }
        if dh_resp.changed() {
            enforce_text_block_rules(tb, Some(StyleToggle::DoubleHeight));
            changed = true;
        }

        let ul_hint = conflict_hint_nl(tb, StyleToggle::Underline);
        let ul_resp = ui.checkbox(&mut tb.style.underline, "Onderstreept");
        if let Some(h) = ul_hint {
            ul_resp.clone().on_hover_text(h);
        }
        if ul_resp.changed() {
            enforce_text_block_rules(tb, Some(StyleToggle::Underline));
            changed = true;
        }

        let up_hint = conflict_hint_nl(tb, StyleToggle::Upperline);
        let up_resp = ui.checkbox(&mut tb.style.upperline, "Bovenstreept");
        if let Some(h) = up_hint {
            up_resp.clone().on_hover_text(h);
        }
        if up_resp.changed() {
            enforce_text_block_rules(tb, Some(StyleToggle::Upperline));
            changed = true;
        }

        let hl_hint = conflict_hint_nl(tb, StyleToggle::Highlighted);
        let hl_resp = ui.checkbox(&mut tb.style.highlighted, "Gemarkeerd");
        if let Some(h) = hl_hint {
            hl_resp.clone().on_hover_text(h);
        }
        if hl_resp.changed() {
            enforce_text_block_rules(tb, Some(StyleToggle::Highlighted));
            changed = true;
        }

        let inv_hint = conflict_hint_nl(tb, StyleToggle::Inverted);
        let inv_resp = ui.checkbox(&mut tb.inverted, "Ondersteboven");
        if let Some(h) = inv_hint {
            inv_resp.clone().on_hover_text(h);
        }
        if inv_resp.changed() {
            enforce_text_block_rules(tb, Some(StyleToggle::Inverted));
            changed = true;
        }

        if ui
            .checkbox(&mut tb.style.use_custom_charset, "Eigen tekens (ESC %)")
            .on_hover_text("Gebruik uw eigen getekende tekens uit de tab 'Eigen Tekens'")
            .changed()
        {
            changed = true;
        }
    });

    changed
}

fn edit_image_block_controls(
    ui: &mut egui::Ui,
    idx: usize,
    img: &mut crate::document::model::ImageBlock,
) -> bool {
    use crate::protocol::graphics::{DitherAlgorithm, GraphicsDensity};

    let mut changed = false;

    let max_w = img.options.density.max_width();
    ui.horizontal(|ui| {
        ui.label("Breedte:");
        if ui
            .add(egui::Slider::new(&mut img.options.width_dots, 16..=max_w).suffix(" dots"))
            .changed()
        {
            changed = true;
        }
    });

    ui.horizontal_wrapped(|ui| {
        ui.label("Uitlijning:");
        for a in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
            if ui
                .selectable_label(img.options.align == a, a.label_nl())
                .clicked()
            {
                img.options.align = a;
                changed = true;
            }
        }
    });

    ui.horizontal(|ui| {
        ui.label("Dithering:");
        egui::ComboBox::from_id_salt(("img_dither", idx))
            .selected_text(img.options.dither.label_nl())
            .show_ui(ui, |ui| {
                for alg in DitherAlgorithm::ALL {
                    if ui
                        .selectable_value(&mut img.options.dither, alg, alg.label_nl())
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
    });

    ui.collapsing("Beeld- & rasterinstellingen", |ui| {
        ui.horizontal(|ui| {
            ui.label("Dichtheid:");
            egui::ComboBox::from_id_salt(("img_density", idx))
                .selected_text(img.options.density.label_nl())
                .show_ui(ui, |ui| {
                    for d in [GraphicsDensity::Single, GraphicsDensity::Double] {
                        if ui
                            .selectable_value(&mut img.options.density, d, d.label_nl())
                            .changed()
                        {
                            let max_w = d.max_width();
                            if img.options.width_dots > max_w {
                                img.options.width_dots = max_w;
                            }
                            changed = true;
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label("Helderheid:");
            if ui
                .add(egui::Slider::new(&mut img.options.brightness, -100..=100))
                .changed()
            {
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Contrast:");
            if ui
                .add(egui::Slider::new(&mut img.options.contrast, -100..=100))
                .changed()
            {
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Drempel:");
            if ui
                .add(egui::Slider::new(&mut img.options.threshold, 0..=255))
                .changed()
            {
                changed = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut img.options.invert, "Inverteren").changed() {
                changed = true;
            }
            if ui
                .checkbox(&mut img.options.unidirectional, "Unidirectioneel")
                .on_hover_text("Strakkere verticale uitlijning voor afbeeldingen (ESC U 1)")
                .changed()
            {
                changed = true;
            }
        });
    });

    changed
}

fn edit_math_block(ui: &mut egui::Ui, idx: usize, mb: &mut MathBlock) -> bool {
    use crate::protocol::graphics::{DitherAlgorithm, GraphicsDensity};

    let mut changed = false;

    ui.horizontal_wrapped(|ui| {
        ui.label("Syntaxis:");
        for s in [MathSyntax::Typst, MathSyntax::Latex] {
            if ui.selectable_label(mb.syntax == s, s.label_nl()).clicked() && mb.syntax != s {
                let was_default = mb.formula.trim() == mb.syntax.default_formula();
                mb.syntax = s;
                if was_default || mb.formula.trim().is_empty() {
                    mb.formula = s.default_formula().into();
                }
                changed = true;
            }
        }

        ui.menu_button("Voorbeelden", |ui| {
            for (name, expr) in mb.syntax.examples() {
                if ui.button(*name).clicked() {
                    mb.formula = (*expr).into();
                    changed = true;
                    ui.close_menu();
                }
            }
        });

        if ui
            .small_button("↻ Render")
            .on_hover_text("Formule direct opnieuw renderen")
            .clicked()
        {
            changed = true;
        }
    });

    let resp = ui.add(
        egui::TextEdit::multiline(&mut mb.formula)
            .font(egui::TextStyle::Monospace)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .hint_text(match mb.syntax {
                MathSyntax::Latex => r"Bijv. \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}",
                MathSyntax::Typst => "Bijv. (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)",
            }),
    );
    if resp.changed() || resp.lost_focus() {
        changed = true;
    }

    ui.horizontal_wrapped(|ui| {
        if ui
            .checkbox(&mut mb.display_mode, "Blokmodus (display)")
            .on_hover_text("Grotere weergave (\\[...\\] in LaTeX, $ ... $ in Typst)")
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(&mut mb.auto_width, "Auto-breedte")
            .on_hover_text("Gebruik de natuurlijke breedte van de formule (tot max. papierbreedte)")
            .changed()
        {
            changed = true;
        }
        for a in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
            if ui
                .selectable_label(mb.image_options.align == a, a.label_nl())
                .clicked()
            {
                mb.image_options.align = a;
                changed = true;
            }
        }
    });

    ui.horizontal(|ui| {
        ui.label("Grootte (DPI):");
        if ui
            .add(egui::Slider::new(&mut mb.dpi, 90..=320).suffix(" dpi"))
            .changed()
        {
            changed = true;
        }
    });

    if !mb.auto_width {
        let max_w = mb.image_options.density.max_width();
        ui.horizontal(|ui| {
            ui.label("Breedte:");
            if ui
                .add(
                    egui::Slider::new(&mut mb.image_options.width_dots, 24..=max_w)
                        .suffix(" dots"),
                )
                .changed()
            {
                changed = true;
            }
        });
    }

    ui.collapsing("Geavanceerde rasteropties", |ui| {
        ui.horizontal(|ui| {
            ui.label("Dichtheid:");
            egui::ComboBox::from_id_salt(("math_density", idx))
                .selected_text(mb.image_options.density.label_nl())
                .show_ui(ui, |ui| {
                    for d in [GraphicsDensity::Single, GraphicsDensity::Double] {
                        if ui
                            .selectable_value(&mut mb.image_options.density, d, d.label_nl())
                            .changed()
                        {
                            let max_w = d.max_width();
                            if mb.image_options.width_dots > max_w {
                                mb.image_options.width_dots = max_w;
                            }
                            changed = true;
                        }
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("Dithering:");
            egui::ComboBox::from_id_salt(("math_dither", idx))
                .selected_text(mb.image_options.dither.label_nl())
                .show_ui(ui, |ui| {
                    for alg in DitherAlgorithm::ALL {
                        if ui
                            .selectable_value(&mut mb.image_options.dither, alg, alg.label_nl())
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("Drempel:");
            if ui
                .add(egui::Slider::new(&mut mb.image_options.threshold, 40..=240))
                .changed()
            {
                changed = true;
            }
        });
    });

    changed
}

fn edit_puzzle_block(
    ui: &mut egui::Ui,
    idx: usize,
    pb: &mut PuzzleBlock,
    thumbs: &mut crate::ui::puzzle_picker::ThumbCache,
    events: &mut BlockEditorEvents,
) -> bool {
    let mut changed = false;

    // Compact selected-puzzle card + modal picker button (no cramped nested scrollbars!)
    egui::Frame::NONE
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                crate::ui::puzzle_picker::puzzle_thumb_framed(ui, thumbs, pb.kind, 56.0, 56.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(pb.kind.label()).strong());
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(pb.kind.blurb())
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        )
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    if ui
                        .small_button("Andere puzzel kiezen…")
                        .on_hover_text("Opent het visuele puzzeloverzicht met zoekfunctie en filters")
                        .clicked()
                    {
                        events.request_puzzle_picker_for_block = Some(idx);
                    }
                });
            });
        });

    let def = registry::def_for(pb.kind);

    // Word search: optional custom word list (comma/space/newline separated).
    // `custom_words` holds the raw text; it is parsed only at generation time,
    // so typing spaces/commas is not eaten by a parse round-trip.
    if pb.kind == crate::puzzles::registry::PuzzleKind::WordSearch {
        ui.add_space(4.0);
        ui.label("Eigen woorden (gescheiden door komma of spatie):");
        if ui
            .add(
                egui::TextEdit::multiline(&mut pb.custom_words)
                    .desired_width(f32::INFINITY)
                    .desired_rows(2)
                    .hint_text("bijv. PRINTER, KOFFIE, MATRIX"),
            )
            .changed()
        {
            if !pb.fixed_seed {
                pb.regenerate();
            }
            changed = true;
        }
        if pb.custom_words.trim().is_empty() {
            ui.weak("Leeg = automatisch uit de lijst met meest gebruikte Nederlandse woorden.");
        }
    }

    if def.sizes().len() > 1 {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Grootte:");
            let eff = pb.effective_size();
            for &s in def.sizes() {
                if ui
                    .selectable_label(eff == s, format!("{s}×{s}"))
                    .clicked()
                    && eff != s
                {
                    pb.size = s;
                    if !pb.fixed_seed {
                        pb.regenerate();
                    }
                    changed = true;
                }
            }
        });
    } else if let Some((min, max)) = def.height_input() {
        // Free height input (Suguru: width fixed, height manual) + quick presets
        ui.add_space(4.0);
        ui.label(format!("Hoogte (breedte vast 8, max {max}):"));
        ui.horizontal_wrapped(|ui| {
            let mut h = pb.effective_size().clamp(min, max);
            if ui
                .add(egui::DragValue::new(&mut h).range(min..=max))
                .changed()
            {
                pb.size = h;
                if !pb.fixed_seed {
                    pb.regenerate();
                }
                changed = true;
            }
            for preset in [10usize, 20, 40, 80] {
                if preset >= min
                    && preset <= max
                    && ui
                        .selectable_label(h == preset, format!("{preset}"))
                        .clicked()
                    && h != preset
                {
                    pb.size = preset;
                    if !pb.fixed_seed {
                        pb.regenerate();
                    }
                    changed = true;
                }
            }
        });
    }

    if !def.difficulties().is_empty() {
        ui.add_space(4.0);
        ui.label("Moeilijkheidsgraad:");
        ui.horizontal_wrapped(|ui| {
            for (i, label) in def.difficulties().iter().enumerate() {
                if ui
                    .selectable_label(pb.difficulty as usize == i, *label)
                    .clicked()
                    && pb.difficulty as usize != i
                {
                    pb.difficulty = i as u8;
                    if !pb.fixed_seed {
                        pb.regenerate();
                    }
                    changed = true;
                }
            }
        });
    }

    ui.add_space(4.0);
    if ui
        .checkbox(&mut pb.show_header_text, "Koptekst en info meedrukken")
        .on_hover_text("Uit = alleen de puzzel afdrukken zonder extra tekst.")
        .changed()
    {
        changed = true;
    }
    if ui
        .checkbox(&mut pb.hide_in_preview, "Verbergen in voorbeeld (niet spieken)")
        .on_hover_text("Toont een plaatshouder in het voorbeeld, maar print wel de echte puzzel.")
        .changed()
    {
        changed = true;
    }
    if ui
        .checkbox(&mut pb.include_solution, "Oplossing onderaan meedrukken")
        .changed()
    {
        changed = true;
    }
    if ui
        .checkbox(&mut pb.print_rules, "Regels meedrukken met de puzzel")
        .on_hover_text("Drukt de spelregels van deze puzzel af onder het rooster.")
        .changed()
    {
        changed = true;
    }

    ui.separator();

    if ui
        .checkbox(
            &mut pb.fixed_seed,
            "Vaste seed (niet automatisch vernieuwen na afdrukken)",
        )
        .changed()
    {
        changed = true;
    }

    ui.horizontal_wrapped(|ui| {
        ui.label("Seed:");
        if ui
            .add_enabled(
                pb.fixed_seed,
                egui::DragValue::new(&mut pb.seed).range(0..=999_999),
            )
            .changed()
        {
            changed = true;
        }
        if ui.button("Nieuwe puzzel genereren").clicked() {
            pb.regenerate();
            changed = true;
        }
    });

    if !pb.fixed_seed {
        ui.weak("Na elke afdruk wordt automatisch een nieuwe puzzel gegenereerd.");
    }

    changed
}

fn edit_sudoku_block(ui: &mut egui::Ui, sb: &mut SudokuBlock) -> bool {
    let mut changed = false;

    ui.label("Moeilijkheidsgraad:");
    ui.horizontal_wrapped(|ui| {
        for diff in SudokuDifficulty::ALL {
            if ui
                .selectable_label(sb.difficulty == diff, diff.label_nl())
                .clicked()
                && sb.difficulty != diff
            {
                sb.difficulty = diff;
                if !sb.fixed_seed {
                    sb.regenerate();
                }
                changed = true;
            }
        }
    });

    ui.add_space(4.0);
    if ui
        .checkbox(&mut sb.show_header_text, "Koptekst en info meedrukken")
        .on_hover_text("Uit = alleen het Sudoku-raster afdrukken zonder extra tekst.")
        .changed()
    {
        changed = true;
    }

    if sb.show_header_text {
        ui.horizontal(|ui| {
            ui.label("Koptekst:");
            if ui
                .add(egui::TextEdit::singleline(&mut sb.title).desired_width(f32::INFINITY))
                .changed()
            {
                changed = true;
            }
        });
    }

    if ui
        .checkbox(&mut sb.hide_in_preview, "Verbergen in voorbeeld (niet spieken)")
        .on_hover_text("Toont een plaatshouder in het voorbeeld, maar print wel de echte Sudoku.")
        .changed()
    {
        changed = true;
    }

    if ui
        .checkbox(
            &mut sb.include_solution,
            "Oplossing onderaan meedrukken",
        )
        .changed()
    {
        changed = true;
    }

    ui.separator();

    if ui
        .checkbox(
            &mut sb.fixed_seed,
            "Vaste seed (niet automatisch vernieuwen na afdrukken)",
        )
        .on_hover_text("Standaard wordt na elke afdruk automatisch een nieuwe Sudoku gegenereerd.")
        .changed()
    {
        changed = true;
    }

    ui.horizontal_wrapped(|ui| {
        ui.label("Seed:");
        if ui
            .add_enabled(
                sb.fixed_seed,
                egui::DragValue::new(&mut sb.seed).range(0..=999_999),
            )
            .changed()
        {
            changed = true;
        }
        if ui.button("Nieuwe Sudoku genereren").clicked() {
            sb.regenerate();
            changed = true;
        }
    });

    if !sb.fixed_seed {
        ui.weak("Na elke afdruk wordt automatisch een nieuwe Sudoku gegenereerd.");
    }

    changed
}

fn edit_suguru_block(ui: &mut egui::Ui, sg: &mut SuguruBlock) -> bool {
    let mut changed = false;

    ui.horizontal_wrapped(|ui| {
        ui.label("Formaat:");
        for sz in [5usize, 6, 7] {
            if ui
                .selectable_label(sg.size == sz, format!("{sz}×{sz}"))
                .clicked()
                && sg.size != sz
            {
                sg.size = sz;
                if !sg.fixed_seed {
                    sg.regenerate();
                }
                changed = true;
            }
        }
    });

    ui.horizontal_wrapped(|ui| {
        ui.label("Moeilijkheidsgraad:");
        for diff in SuguruDifficulty::ALL {
            if ui
                .selectable_label(sg.difficulty == diff, diff.label_nl())
                .clicked()
                && sg.difficulty != diff
            {
                sg.difficulty = diff;
                if !sg.fixed_seed {
                    sg.regenerate();
                }
                changed = true;
            }
        }
    });

    ui.add_space(4.0);
    if ui
        .checkbox(&mut sg.show_header_text, "Koptekst en info meedrukken")
        .changed()
    {
        changed = true;
    }
    if sg.show_header_text {
        ui.horizontal(|ui| {
            ui.label("Koptekst:");
            if ui
                .add(egui::TextEdit::singleline(&mut sg.title).desired_width(f32::INFINITY))
                .changed()
            {
                changed = true;
            }
        });
    }
    if ui
        .checkbox(&mut sg.hide_in_preview, "Verbergen in voorbeeld (niet spieken)")
        .changed()
    {
        changed = true;
    }
    if ui
        .checkbox(&mut sg.include_solution, "Oplossing onderaan meedrukken")
        .changed()
    {
        changed = true;
    }

    ui.separator();
    if ui
        .checkbox(
            &mut sg.fixed_seed,
            "Vaste seed (niet automatisch vernieuwen na afdrukken)",
        )
        .changed()
    {
        changed = true;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Seed:");
        if ui
            .add_enabled(
                sg.fixed_seed,
                egui::DragValue::new(&mut sg.seed).range(0..=999_999),
            )
            .changed()
        {
            changed = true;
        }
        if ui.button("Nieuwe Suguru genereren").clicked() {
            sg.regenerate();
            changed = true;
        }
    });
    if !sg.fixed_seed {
        ui.weak("Na elke afdruk wordt automatisch een nieuwe Suguru gegenereerd.");
    }

    changed
}

fn edit_nonogram_block(ui: &mut egui::Ui, ng: &mut NonogramBlock) -> bool {
    let mut changed = false;

    ui.horizontal_wrapped(|ui| {
        ui.label("Formaat:");
        for sz in [5usize, 8, 10] {
            if ui
                .selectable_label(ng.size == sz, format!("{sz}×{sz}"))
                .clicked()
                && ng.size != sz
            {
                ng.size = sz;
                if !ng.fixed_seed {
                    ng.regenerate();
                }
                changed = true;
            }
        }
    });

    ui.add_space(4.0);
    if ui
        .checkbox(&mut ng.show_header_text, "Koptekst en info meedrukken")
        .changed()
    {
        changed = true;
    }
    if ng.show_header_text {
        ui.horizontal(|ui| {
            ui.label("Koptekst:");
            if ui
                .add(egui::TextEdit::singleline(&mut ng.title).desired_width(f32::INFINITY))
                .changed()
            {
                changed = true;
            }
        });
    }
    if ui
        .checkbox(&mut ng.hide_in_preview, "Verbergen in voorbeeld (niet spieken)")
        .changed()
    {
        changed = true;
    }
    if ui
        .checkbox(&mut ng.include_solution, "Oplossing onderaan meedrukken")
        .changed()
    {
        changed = true;
    }

    ui.separator();
    if ui
        .checkbox(
            &mut ng.fixed_seed,
            "Vaste seed (niet automatisch vernieuwen na afdrukken)",
        )
        .changed()
    {
        changed = true;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Seed:");
        if ui
            .add_enabled(
                ng.fixed_seed,
                egui::DragValue::new(&mut ng.seed).range(0..=999_999),
            )
            .changed()
        {
            changed = true;
        }
        if ui.button("Nieuw Nonogram genereren").clicked() {
            ng.regenerate();
            changed = true;
        }
    });
    if !ng.fixed_seed {
        ui.weak("Na elke afdruk wordt automatisch een nieuw Nonogram gegenereerd.");
    }

    changed
}

fn edit_wikipedia_block(ui: &mut egui::Ui, idx: usize, wb: &mut WikipediaBlock) -> bool {
    let mut changed = false;

    ui.label("Artikelnaam of Wikipedia-URL:");
    ui.add(
        egui::TextEdit::singleline(&mut wb.query)
            .desired_width(f32::INFINITY)
            .hint_text("Bijv. Matrixprinter of https://nl.wikipedia.org/wiki/..."),
    );

    ui.horizontal_wrapped(|ui| {
        ui.label("Taal:");
        for (code, label) in [("nl", "NL"), ("en", "EN"), ("de", "DE"), ("fr", "FR")] {
            if ui.selectable_label(wb.lang == code, label).clicked() {
                wb.lang = code.into();
            }
        }
        let limit = if wb.unlimited_paragraphs {
            usize::MAX
        } else {
            wb.max_paragraphs
        };
        if ui.button("Ophalen").clicked() {
            match fetch_wikipedia_article(&wb.query, &wb.lang, wb.summary_only, limit) {
                Ok(art) => {
                    wb.lang = art.lang;
                    wb.fetched_title = art.title;
                    wb.fetched_markdown = art.markdown_body;
                    wb.fetched_url = art.url;
                    wb.last_error = None;
                    changed = true;
                }
                Err(e) => {
                    wb.last_error = Some(e);
                }
            }
        }
        if ui
            .button("Willekeurig")
            .on_hover_text("Haalt een willekeurig Wikipedia-artikel op")
            .clicked()
        {
            match fetch_random_wikipedia_title(&wb.lang).and_then(|title| {
                wb.query = title;
                fetch_wikipedia_article(&wb.query, &wb.lang, wb.summary_only, limit)
            }) {
                Ok(art) => {
                    wb.lang = art.lang;
                    wb.fetched_title = art.title;
                    wb.fetched_markdown = art.markdown_body;
                    wb.fetched_url = art.url;
                    wb.last_error = None;
                    changed = true;
                }
                Err(e) => {
                    wb.last_error = Some(e);
                }
            }
        }
    });

    if let Some(err) = &wb.last_error {
        ui.colored_label(egui::Color32::from_rgb(240, 110, 100), err);
    }

    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut wb.summary_only, "Alleen inleiding (samenvatting)");
        if ui
            .checkbox(&mut wb.include_source_footer, "Bron-URL onderaan")
            .changed()
        {
            changed = true;
        }
    });

    if !wb.summary_only {
        ui.horizontal_wrapped(|ui| {
            ui.label("Max. alinea's:");
            ui.checkbox(&mut wb.unlimited_paragraphs, "∞ (Alles)")
                .on_hover_text("Haal alle alinea's van het volledige artikel op");
            if !wb.unlimited_paragraphs {
                ui.add(egui::Slider::new(&mut wb.max_paragraphs, 1..=20));
            }
        });
    }

    ui.horizontal(|ui| {
        ui.label("Lettertype:");
        egui::ComboBox::from_id_salt(("wiki_font", idx))
            .selected_text(wb.font.label_nl())
            .show_ui(ui, |ui| {
                for f in [
                    FontKind::Font5x9TwoPulse,
                    FontKind::Font7x9HalfDot,
                    FontKind::Font5x9ThreePulse,
                ] {
                    if ui.selectable_value(&mut wb.font, f, f.label_nl()).changed() {
                        changed = true;
                    }
                }
            });
    });

    if !wb.fetched_title.is_empty() {
        ui.separator();
        ui.weak(format!(
            "Opgehaald: {} ({} tekens)",
            wb.fetched_title,
            wb.fetched_markdown.chars().count()
        ));
        if ui
            .add(
                egui::TextEdit::multiline(&mut wb.fetched_markdown)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(5)
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            changed = true;
        }
    }

    changed
}
