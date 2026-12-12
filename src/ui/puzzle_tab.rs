//! "Puzzels" workspace tab: pick a puzzle, hit one button, and it is generated
//! and sent straight to the printer — no WYSIWYG document editing involved.

use eframe::egui;

use crate::document::compiler::compile_document;
use crate::document::model::{Document, DocumentBlock, PuzzleBlock};
use crate::document::profile::PrinterProfile;
use crate::puzzles::registry::{self, PuzzleKind};
use crate::puzzles::sudoku::next_random_seed;
use crate::ui::printer_panel::PrinterPanelState;
use crate::ui::puzzle_picker::{ThumbCache, puzzle_picker_grid, puzzle_search_box};

/// State for the one-click puzzle workspace tab.
pub struct PuzzleTabState {
    pub kind: PuzzleKind,
    pub size: usize,
    pub difficulty: u8,
    pub include_solution: bool,
    pub print_rules: bool,
    pub fixed_seed: bool,
    pub seed: u64,
    pub custom_words_text: String,
}

impl Default for PuzzleTabState {
    fn default() -> Self {
        Self {
            kind: PuzzleKind::Sudoku,
            size: 0,
            difficulty: 1,
            include_solution: false,
            print_rules: true,
            fixed_seed: false,
            seed: next_random_seed(99),
            custom_words_text: String::new(),
        }
    }
}

/// Render the one-click puzzle tab. Returns nothing; reports via `status_message`.
pub fn show_puzzle_tab(
    ui: &mut egui::Ui,
    state: &mut PuzzleTabState,
    thumbs: &mut ThumbCache,
    profile: &PrinterProfile,
    printer_state: &mut PrinterPanelState,
    status_message: &mut String,
) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new("Puzzels genereren & afdrukken").heading());
    ui.weak("Kies links een puzzel, stel rechts de opties in en klik op één knop om af te drukken.");
    ui.add_space(6.0);

    ui.columns(2, |cols| {
        // Left panel: puzzle selection
        let ui = &mut cols[0];
        let query = puzzle_search_box(ui, "puzzle_tab_search");
        egui::ScrollArea::vertical()
            .id_salt("puzzle_tab_picker_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if puzzle_picker_grid(ui, thumbs, &mut state.kind, 3, &query) {
                    state.size = 0;
                }
            });

        // Right panel: selected puzzle + options + print button
        let ui = &mut cols[1];
        egui::ScrollArea::vertical()
            .id_salt("puzzle_tab_options_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);

                // The one-click actions, prominent at the top: print, or export as PNG
                let build_doc = |state: &PuzzleTabState| Document {
                    title: format!("Puzzel: {}", state.kind.label()),
                    blocks: vec![DocumentBlock::Puzzle(PuzzleBlock {
                        kind: state.kind,
                        show_header_text: true,
                        size: state.size,
                        difficulty: state.difficulty,
                        include_solution: state.include_solution,
                        print_rules: state.print_rules,
                        custom_words: state.custom_words_text.clone(),
                        hide_in_preview: false,
                        fixed_seed: state.fixed_seed,
                        seed: state.seed,
                    })],
                    ..Default::default()
                };
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 6.0) / 2.0;
                    let print_btn = ui.add_sized(
                        [w.max(120.0), 44.0],
                        egui::Button::new(egui::RichText::new("Genereer & afdruk nu").strong()),
                    );
                    let png_btn = ui
                        .add_sized(
                            [w.max(120.0), 44.0],
                            egui::Button::new(egui::RichText::new("Genereer & PNG").strong()),
                        )
                        .on_hover_text("Genereer de puzzel en sla de bon af als PNG (i.p.v. afdrukken)");
                    if print_btn.clicked() || png_btn.clicked() {
                        if !state.fixed_seed {
                            state.seed = next_random_seed(state.seed.wrapping_add(1));
                        }
                        let doc = build_doc(state);
                        let compiled = compile_document(&doc, profile);
                        if print_btn.clicked() {
                            match printer_state.send_bytes(&compiled.bytes) {
                                Ok(msg) => {
                                    *status_message = format!(
                                        "{msg} ({} bytes als ‘{}’, seed #{})",
                                        compiled.bytes.len(),
                                        state.kind.label(),
                                        state.seed % 1_000_000
                                    );
                                }
                                Err(e) => *status_message = format!("Afdrukfout: {e}"),
                            }
                        } else {
                            match crate::ui::png_export::export_png(
                                &compiled,
                                profile,
                                "Puzzel exporteren als PNG",
                                "puzzel.png",
                            ) {
                                Some(Ok(msg)) => *status_message = msg,
                                Some(Err(e)) => *status_message = e,
                                None => {}
                            }
                        }
                    }
                });
                ui.weak(if state.fixed_seed {
                    format!("Vaste seed #{} — elke afdruk is identiek.", state.seed % 1_000_000)
                } else {
                    "Elke afdruk genereert automatisch een nieuwe puzzel.".into()
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                // Currently selected puzzle
                ui.label(egui::RichText::new("Geselecteerd").strong().small());
                ui.horizontal(|ui| {
                    crate::ui::puzzle_picker::puzzle_thumb(ui, thumbs, state.kind, 72.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(state.kind.label()).strong());
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(state.kind.blurb())
                                    .small()
                                    .color(ui.visuals().weak_text_color()),
                            )
                            .wrap(),
                        );
                    });
                });

                ui.add_space(10.0);

                // Options
                let def = registry::def_for(state.kind);
                if def.sizes().len() > 1 {
                    ui.horizontal(|ui| {
                        ui.label("Grootte:");
                        let eff = if state.size == 0 { def.default_size() } else { state.size };
                        egui::ComboBox::from_id_salt("tab_puzzle_size")
                            .selected_text(format!("{eff}×{eff}"))
                            .show_ui(ui, |ui| {
                                for s in def.sizes() {
                                    ui.selectable_value(&mut state.size, *s, format!("{s}×{s}"));
                                }
                            });
                    });
                    ui.add_space(6.0);
                } else if let Some((min, max)) = def.height_input() {
                    ui.horizontal(|ui| {
                        ui.label("Hoogte:");
                        let mut h = (if state.size == 0 { def.default_size() } else { state.size }).clamp(min, max);
                        if ui
                            .add(egui::DragValue::new(&mut h).range(min..=max))
                            .changed()
                        {
                            state.size = h;
                        }
                        ui.weak(format!("(breedte is altijd 8, max {max})"));
                    });
                    ui.add_space(6.0);
                }
                if !def.difficulties().is_empty() {
                    ui.label("Moeilijkheidsgraad:");
                    ui.horizontal_wrapped(|ui| {
                        for (i, label) in def.difficulties().iter().enumerate() {
                            if ui
                                .selectable_label(state.difficulty as usize == i, *label)
                                .clicked()
                            {
                                state.difficulty = i as u8;
                            }
                        }
                    });
                    ui.add_space(6.0);
                }

                // Custom words (word search only)
                if state.kind == PuzzleKind::WordSearch {
                    ui.label("Eigen woorden (komma-gescheiden, leeg = standaardlijst):");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.custom_words_text)
                            .desired_width(f32::INFINITY)
                            .hint_text("bijv. PRINTER, KOFFIE, MATRIX"),
                    );
                    ui.add_space(6.0);
                }

                ui.checkbox(&mut state.include_solution, "Oplossing meedrukken");
                ui.checkbox(&mut state.print_rules, "Regels meedrukken met de puzzel");
                ui.checkbox(&mut state.fixed_seed, "Vaste seed (niet automatisch vernieuwen)");
                ui.horizontal_wrapped(|ui| {
                    ui.label("Seed:");
                    ui.label(format!("#{}", state.seed % 1_000_000));
                    if ui.button("Nieuwe seed").clicked() {
                        state.seed = next_random_seed(state.seed.wrapping_add(1));
                    }
                });
            });
    });
}
