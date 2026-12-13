//! "Puzzels" workspace tab: a clean two-pane Puzzle Studio.
//! Left: filterable visual catalog where all puzzles are scannable at a glance.
//! Right: focused configuration inspector, rules preview, and one-click Print / PNG / Editor actions.

use eframe::egui;

use crate::document::compiler::compile_document;
use crate::document::model::{Document, DocumentBlock, PuzzleBlock};
use crate::document::profile::PrinterProfile;
use crate::puzzles::registry::{self, PuzzleKind};
use crate::puzzles::sudoku::next_random_seed;
use crate::ui::printer_panel::PrinterPanelState;
use crate::ui::puzzle_picker::{
    PuzzleFilterGroup, PuzzlePickerFilter, ThumbCache, puzzle_thumb_framed, show_picker_filters,
    show_puzzle_grid,
};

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
    pub filter: PuzzlePickerFilter,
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
            filter: PuzzlePickerFilter::default(),
        }
    }
}

impl PuzzleTabState {
    pub fn to_puzzle_block(&self) -> PuzzleBlock {
        PuzzleBlock {
            kind: self.kind,
            show_header_text: true,
            size: self.size,
            difficulty: self.difficulty,
            include_solution: self.include_solution,
            print_rules: self.print_rules,
            custom_words: self.custom_words_text.clone(),
            hide_in_preview: false,
            fixed_seed: self.fixed_seed,
            seed: self.seed,
        }
    }
}

/// Optional action returned to `BonnenPrinterApp`.
pub enum PuzzleTabAction {
    None,
    AddToEditor(PuzzleBlock),
}

/// Render the left/center visual puzzle catalog (for `CentralPanel`).
pub fn show_puzzle_catalog(
    ui: &mut egui::Ui,
    state: &mut PuzzleTabState,
    thumbs: &mut ThumbCache,
) {
    ui.heading("Puzzels");
    ui.weak("Kies een puzzel uit het overzicht — rechts stel je de opties in en druk je direct af.");
    ui.add_space(6.0);

    show_picker_filters(ui, &mut state.filter);
    ui.add_space(6.0);

    egui::ScrollArea::vertical()
        .id_salt("puzzle_tab_catalog_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let res = show_puzzle_grid(ui, thumbs, &mut state.kind, &state.filter);
            if res.changed {
                state.size = 0;
            }
        });
}

/// Render the right-hand puzzle inspector & one-click Print / PNG / Editor actions (for `SidePanel::right`).
pub fn show_puzzle_inspector(
    ui: &mut egui::Ui,
    state: &mut PuzzleTabState,
    thumbs: &mut ThumbCache,
    profile: &PrinterProfile,
    printer_state: &mut PrinterPanelState,
    status_message: &mut String,
) -> PuzzleTabAction {
    let mut action = PuzzleTabAction::None;

    egui::ScrollArea::vertical()
        .id_salt("puzzle_tab_inspector_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Hero summary card (full width to match action buttons)
            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        puzzle_thumb_framed(ui, thumbs, state.kind, 84.0, 84.0);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(state.kind.label()).heading().strong());
                            ui.label(
                                egui::RichText::new(
                                    PuzzleFilterGroup::group_for(state.kind).label_nl(),
                                )
                                .small()
                                .color(ui.visuals().selection.bg_fill),
                            );
                            ui.add_space(2.0);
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

                    let def = registry::def_for(state.kind);
                    let rules = def.rules();
                    if !rules.is_empty() {
                        ui.add_space(6.0);
                        ui.collapsing("Spelregels bekijken", |ui| {
                            for line in rules {
                                ui.label(egui::RichText::new(format!("• {line}")).small());
                            }
                        });
                    }
                });

            ui.add_space(10.0);

            // Primary Print & Export Actions
            let build_doc = |state: &PuzzleTabState| Document {
                title: format!("Puzzel: {}", state.kind.label()),
                blocks: vec![DocumentBlock::Puzzle(state.to_puzzle_block())],
                ..Default::default()
            };

            let print_btn = ui.add_sized(
                [ui.available_width(), 42.0],
                egui::Button::new(
                    egui::RichText::new(format!("Genereer & {} afdrukken", state.kind.label()))
                        .strong(),
                )
                .fill(ui.visuals().selection.bg_fill),
            );

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 8.0) / 2.0;
                let png_btn = ui
                    .add_sized([half.max(100.0), 34.0], egui::Button::new("Opslaan als PNG"))
                    .on_hover_text("Genereer de puzzel en sla de bon op als PNG-afbeelding");
                let editor_btn = ui
                    .add_sized([half.max(100.0), 34.0], egui::Button::new("+ Naar Editor"))
                    .on_hover_text("Voeg deze puzzel toe aan je document in de Editor-werkruimte");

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
                                    "{msg} ({} bytes als '{}', seed #{})",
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

                if editor_btn.clicked() {
                    action = PuzzleTabAction::AddToEditor(state.to_puzzle_block());
                }
            });

            ui.add_space(4.0);
            ui.weak(if state.fixed_seed {
                format!(
                    "Vaste seed #{} — elke afdruk is identiek.",
                    state.seed % 1_000_000
                )
            } else {
                "Elke afdruk genereert automatisch een nieuwe unieke puzzel.".into()
            });

            ui.add_space(10.0);

            // Options card (full width to match action buttons)
            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new("Instellingen").strong());
                    ui.add_space(6.0);

                    let def = registry::def_for(state.kind);
                    if def.sizes().len() > 1 {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Formaat:");
                            let eff = if state.size == 0 {
                                def.default_size()
                            } else {
                                state.size
                            };
                            for &s in def.sizes() {
                                if ui
                                    .selectable_label(eff == s, format!("{s}×{s}"))
                                    .clicked()
                                {
                                    state.size = s;
                                }
                            }
                        });
                        ui.add_space(6.0);
                    } else if let Some((min, max)) = def.height_input() {
                        ui.label("Hoogte (breedte is vast 8 kolommen):");
                        let mut h = (if state.size == 0 {
                            def.default_size()
                        } else {
                            state.size
                        })
                        .clamp(min, max);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(egui::DragValue::new(&mut h).range(min..=max))
                                .changed()
                            {
                                state.size = h;
                            }
                            for preset in [10usize, 20, 40, 80] {
                                if preset >= min
                                    && preset <= max
                                    && ui
                                        .selectable_label(h == preset, format!("{preset}"))
                                        .clicked()
                                {
                                    state.size = preset;
                                }
                            }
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

                    if state.kind == PuzzleKind::WordSearch {
                        ui.label("Eigen woorden (leeg = Nederlandse woordenlijst):");
                        ui.add(
                            egui::TextEdit::multiline(&mut state.custom_words_text)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .hint_text("bijv. PRINTER, KOFFIE, MATRIX"),
                        );
                        ui.add_space(6.0);
                    }

                    ui.checkbox(&mut state.include_solution, "Oplossing meedrukken");
                    ui.checkbox(
                        &mut state.print_rules,
                        "Spelregels meedrukken onder de puzzel",
                    );

                    ui.separator();

                    ui.checkbox(
                        &mut state.fixed_seed,
                        "Vaste seed (niet vernieuwen na afdrukken)",
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Seed:");
                        ui.add_enabled(
                            state.fixed_seed,
                            egui::DragValue::new(&mut state.seed).range(0..=999_999),
                        );
                        if ui.button("Nieuwe seed").clicked() {
                            state.seed = next_random_seed(state.seed.wrapping_add(1));
                        }
                    });
                });
        });

    action
}
