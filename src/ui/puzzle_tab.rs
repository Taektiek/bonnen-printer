//! "Puzzels" workspace tab: pick a puzzle, hit one button, and it is generated
//! and sent straight to the printer — no WYSIWYG document editing involved.

use eframe::egui;

use crate::document::compiler::compile_document;
use crate::document::model::{Document, DocumentBlock, PuzzleBlock};
use crate::document::profile::PrinterProfile;
use crate::puzzles::registry::{self, PuzzleKind};
use crate::puzzles::sudoku::next_random_seed;
use crate::ui::printer_panel::PrinterPanelState;
use crate::ui::puzzle_picker::{ThumbCache, puzzle_picker_grid};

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
    egui::ScrollArea::vertical()
        .id_salt("puzzle_tab_scroll")
        .show(ui, |ui| {
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Puzzels genereren & afdrukken").heading());
            ui.weak("Kies een puzzel en klik op één knop: de puzzel wordt gegenereerd en direct naar de printer gestuurd.");
            ui.add_space(8.0);

            // Visual picker
            if puzzle_picker_grid(ui, thumbs, &mut state.kind, 5) {
                state.size = 0;
            }

            ui.add_space(10.0);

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

            // Options row
            let def = registry::def_for(state.kind);
            ui.horizontal_wrapped(|ui| {
                if def.sizes().len() > 1 {
                    ui.label("Grootte:");
                    let eff = if state.size == 0 { def.default_size() } else { state.size };
                    egui::ComboBox::from_id_salt("tab_puzzle_size")
                        .selected_text(format!("{eff}×{eff}"))
                        .show_ui(ui, |ui| {
                            for s in def.sizes() {
                                ui.selectable_value(&mut state.size, *s, format!("{s}×{s}"));
                            }
                        });
                }
                if !def.difficulties().is_empty() {
                    ui.separator();
                    ui.label("Moeilijkheid:");
                    for (i, label) in def.difficulties().iter().enumerate() {
                        if ui
                            .selectable_label(state.difficulty as usize == i, *label)
                            .clicked()
                        {
                            state.difficulty = i as u8;
                        }
                    }
                }
                ui.separator();
                ui.checkbox(&mut state.include_solution, "Oplossing meedrukken");
                ui.checkbox(&mut state.print_rules, "Regels meedrukken");
                ui.checkbox(&mut state.fixed_seed, "Vaste seed");
            });

            ui.add_space(12.0);

            // The one-click action
            let btn = ui.add_sized(
                [220.0, 40.0],
                egui::Button::new(egui::RichText::new("Genereer & afdruk nu").strong()),
            );
            if btn.clicked() {
                if !state.fixed_seed {
                    state.seed = next_random_seed(state.seed.wrapping_add(1));
                }
                let custom_words: Vec<String> = state
                    .custom_words_text
                    .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
                    .map(str::trim)
                    .filter(|w| !w.is_empty())
                    .map(str::to_string)
                    .collect();
                let block = PuzzleBlock {
                    kind: state.kind,
                    show_header_text: true,
                    size: state.size,
                    difficulty: state.difficulty,
                    include_solution: state.include_solution,
                    print_rules: state.print_rules,
                    custom_words,
                    hide_in_preview: false,
                    fixed_seed: state.fixed_seed,
                    seed: state.seed,
                };
                let doc = Document {
                    title: format!("Puzzel: {}", state.kind.label()),
                    blocks: vec![DocumentBlock::Puzzle(block)],
                    ..Default::default()
                };
                let compiled = compile_document(&doc, profile);
                match printer_state.send_bytes(&compiled.bytes) {
                    Ok(msg) => {
                        *status_message = format!(
                            "{msg} ({} gebundeld als ‘{}’, seed #{})",
                            compiled.bytes.len(),
                            state.kind.label(),
                            state.seed % 1_000_000
                        );
                    }
                    Err(e) => *status_message = format!("Afdrukfout: {e}"),
                }
            }
            ui.weak(if state.fixed_seed {
                format!("Vaste seed #{} — elke afdruk is identiek.", state.seed % 1_000_000)
            } else {
                "Elke afdruk genereert automatisch een nieuwe puzzel.".into()
            });
        });
}
