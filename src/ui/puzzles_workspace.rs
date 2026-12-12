use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui;

use crate::document::model::Document;
use crate::puzzles::sudoku::{
    SudokuDifficulty, SudokuPuzzle, build_sudoku_document, generate_sudoku,
};

pub struct PuzzlesWorkspaceState {
    pub difficulty: SudokuDifficulty,
    pub title: String,
    pub include_solution: bool,
    pub current: SudokuPuzzle,
    pub doc: Document,
}

impl Default for PuzzlesWorkspaceState {
    fn default() -> Self {
        let seed = next_random_seed(1);
        let difficulty = SudokuDifficulty::Medium;
        let title = "SUDOKU".to_string();
        let include_solution = false;
        let current = generate_sudoku(difficulty, seed);
        let doc = build_sudoku_document(&current, &title, include_solution);
        Self {
            difficulty,
            title,
            include_solution,
            current,
            doc,
        }
    }
}

impl PuzzlesWorkspaceState {
    pub fn regenerate(&mut self) {
        let seed = next_random_seed(self.current.seed.wrapping_add(1));
        self.current = generate_sudoku(self.difficulty, seed);
        self.rebuild_doc();
    }

    pub fn rebuild_doc(&mut self) {
        self.doc = build_sudoku_document(&self.current, &self.title, self.include_solution);
    }
}

fn next_random_seed(salt: u64) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678);
    nanos ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

#[derive(Default)]
pub struct PuzzlesWorkspaceEvents {
    pub doc_changed: bool,
    pub request_print: bool,
    pub request_send_to_editor: bool,
}

/// Dutch "Puzzels" workspace tab (currently featuring Sudoku generator; ready for more puzzles).
pub fn show_puzzles_workspace(
    ui: &mut egui::Ui,
    state: &mut PuzzlesWorkspaceState,
) -> PuzzlesWorkspaceEvents {
    let mut events = PuzzlesWorkspaceEvents::default();

    ui.heading("Puzzels — Sudoku");
    ui.weak("Genereer een unieke Sudoku-puzzel voor op de bonnenprinter.");
    ui.add_space(6.0);

    egui::ScrollArea::vertical()
        .id_salt("puzzles_workspace_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Koptekst:").strong());
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut state.title)
                                .desired_width(f32::INFINITY),
                        )
                        .changed()
                    {
                        state.rebuild_doc();
                        events.doc_changed = true;
                    }

                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Moeilijkheidsgraad:").strong());
                    ui.horizontal_wrapped(|ui| {
                        for diff in SudokuDifficulty::ALL {
                            if ui
                                .selectable_label(state.difficulty == diff, diff.label_nl())
                                .clicked()
                                && state.difficulty != diff
                            {
                                state.difficulty = diff;
                                state.regenerate();
                                events.doc_changed = true;
                            }
                        }
                    });

                    ui.add_space(6.0);
                    if ui
                        .checkbox(
                            &mut state.include_solution,
                            "Oplossing onderaan meedrukken (na scheurlijn)",
                        )
                        .changed()
                    {
                        state.rebuild_doc();
                        events.doc_changed = true;
                    }

                    ui.add_space(8.0);
                    ui.weak(format!(
                        "Huidige puzzel: {} — {} ingevulde cijfers (seed #{})",
                        state.current.difficulty.label_nl(),
                        state.current.clue_count,
                        state.current.seed % 100_000
                    ));

                    ui.add_space(8.0);
                    let gen_btn = egui::Button::new(
                        egui::RichText::new("Nieuwe Sudoku genereren").strong(),
                    )
                    .min_size(egui::vec2(ui.available_width(), 34.0));
                    if ui.add(gen_btn).clicked() {
                        state.regenerate();
                        events.doc_changed = true;
                    }
                });

            ui.add_space(10.0);

            let print_btn = egui::Button::new(
                egui::RichText::new("Sudoku afdrukken (Ctrl+P)").strong(),
            )
            .min_size(egui::vec2(ui.available_width(), 36.0));
            if ui.add(print_btn).clicked() {
                events.request_print = true;
            }

            ui.add_space(4.0);
            let editor_btn = egui::Button::new("Toevoegen aan Editor-document")
                .min_size(egui::vec2(ui.available_width(), 30.0));
            if ui
                .add(editor_btn)
                .on_hover_text("Voegt deze Sudoku toe als blokken in je hoofd-document in de Editor")
                .clicked()
            {
                events.request_send_to_editor = true;
            }
        });

    events
}
