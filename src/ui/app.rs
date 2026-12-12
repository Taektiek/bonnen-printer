use eframe::egui;

use crate::document::compiler::{CompiledDocument, compile_document};
use crate::document::model::{Document, DocumentBlock, ImageBlock, TextAlign, TextBlock, TextStyle};
use crate::document::profile::PrinterProfile;
use crate::transport::PrinterTransport;
use crate::transport::mock::MockTransport;

use super::block_editor::show_block_editor;
use super::custom_char_editor::{CustomCharEditorState, show_custom_char_editor};
use super::file_dialog::{pick_open_file, pick_save_file};
use super::preview::PreviewState;
use super::symbol_picker::show_symbol_picker_window;

pub struct BonnenPrinterApp {
    pub doc: Document,
    pub profile: PrinterProfile,
    pub compiled: CompiledDocument,
    pub selected_block: Option<usize>,
    pub preview: PreviewState,
    pub custom_char_state: CustomCharEditorState,
    pub symbol_picker_target: Option<usize>,
    pub mock_transport: MockTransport,
    pub status_message: String,
}

impl BonnenPrinterApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let doc = Document::default();
        let profile = PrinterProfile::default();
        let compiled = compile_document(&doc, &profile);
        Self {
            doc,
            profile,
            compiled,
            selected_block: Some(0),
            preview: PreviewState::default(),
            custom_char_state: CustomCharEditorState::default(),
            symbol_picker_target: None,
            mock_transport: MockTransport::default(),
            status_message: "Gereed — verbonden met Virtuele SP300 (testmodus).".into(),
        }
    }

    pub fn recompile(&mut self) {
        self.compiled = compile_document(&self.doc, &self.profile);
        self.preview.mark_dirty();
    }

    fn handle_add_image(&mut self) {
        if let Some(path) = pick_open_file(
            "Afbeelding kiezen",
            "Afbeeldingen",
            &["png", "jpg", "jpeg", "bmp", "gif", "webp"],
        ) {
            match std::fs::read(&path) {
                Ok(raw) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "afbeelding".into());
                    match ImageBlock::from_bytes(name, &raw) {
                        Ok(block) => {
                            self.doc.blocks.push(DocumentBlock::Image(block));
                            self.selected_block = Some(self.doc.blocks.len() - 1);
                            self.recompile();
                            self.status_message = "Afbeelding toegevoegd.".into();
                        }
                        Err(e) => self.status_message = format!("Fout: {e}"),
                    }
                }
                Err(e) => {
                    self.status_message = format!("Kan bestand niet lezen: {e}");
                }
            }
        }
    }
}

impl eframe::App for BonnenPrinterApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.preview.ensure_updated(ctx, &self.compiled, &self.profile);

        // Top menu bar
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.label(egui::RichText::new("🖨 Bonnen-printer (Star SP300)").strong());
                ui.separator();

                if ui.button("📄 Nieuw").clicked() {
                    self.doc = Document::default();
                    self.selected_block = Some(0);
                    self.recompile();
                    self.status_message = "Nieuw document aangemaakt.".into();
                }
                if ui.button("📂 Openen").clicked() {
                    if let Some(path) =
                        pick_open_file("Document openen", "Bonnen-document", &["json"])
                    {
                        match std::fs::read_to_string(&path)
                            .map_err(|e| e.to_string())
                            .and_then(|s| Document::from_json(&s).map_err(|e| e.to_string()))
                        {
                            Ok(loaded) => {
                                self.doc = loaded;
                                self.selected_block = if self.doc.blocks.is_empty() {
                                    None
                                } else {
                                    Some(0)
                                };
                                self.recompile();
                                self.status_message =
                                    format!("Geopend: {}", path.display());
                            }
                            Err(e) => {
                                self.status_message = format!("Openen mislukt: {e}");
                            }
                        }
                    }
                }
                if ui.button("💾 Opslaan").clicked() {
                    if let Some(path) = pick_save_file("Document opslaan", "bon.bon.json") {
                        match self
                            .doc
                            .to_json_pretty()
                            .map_err(|e| e.to_string())
                            .and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()))
                        {
                            Ok(()) => {
                                self.status_message =
                                    format!("Opgeslagen: {}", path.display());
                            }
                            Err(e) => {
                                self.status_message = format!("Opslaan mislukt: {e}");
                            }
                        }
                    }
                }

                ui.separator();

                if ui
                    .button(egui::RichText::new("🖨 Afdrukken").strong())
                    .clicked()
                {
                    match self.mock_transport.send(&self.compiled.bytes) {
                        Ok(()) => {
                            self.status_message = format!(
                                "Verzonden ({} bytes) naar {}.",
                                self.compiled.bytes.len(),
                                self.mock_transport.name()
                            );
                        }
                        Err(e) => {
                            self.status_message = format!("Afdrukfout: {e}");
                        }
                    }
                }
            });
        });

        // Bottom status bar
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status_message);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(format!(
                        "{} blokken | {} commando's | {} bytes",
                        self.doc.blocks.len(),
                        self.compiled.commands.len(),
                        self.compiled.bytes.len()
                    ));
                });
            });
        });

        // Left panel: Block editor
        egui::SidePanel::left("block_editor_panel")
            .default_width(380.0)
            .min_width(300.0)
            .show(ctx, |ui| {
                let events = show_block_editor(
                    ui,
                    &mut self.doc,
                    &self.profile,
                    &mut self.selected_block,
                );
                if events.changed {
                    self.recompile();
                }
                if events.request_add_image {
                    self.handle_add_image();
                }
                if let Some(target) = events.request_symbol_picker_for_block {
                    self.symbol_picker_target = Some(target);
                }
            });

        // Right panel: Custom character editor (more tabs added in Phase 8)
        egui::SidePanel::right("tools_panel")
            .default_width(340.0)
            .min_width(280.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let ev = show_custom_char_editor(
                        ui,
                        &mut self.doc.custom_chars,
                        &mut self.custom_char_state,
                    );
                    if ev.changed {
                        self.recompile();
                    }
                    if let Some(code) = ev.insert_char_code {
                        self.doc.blocks.push(DocumentBlock::Text(TextBlock {
                            text: (code as char).to_string().repeat(5),
                            align: TextAlign::Center,
                            style: TextStyle {
                                use_custom_charset: true,
                                double_width: true,
                                ..Default::default()
                            },
                            ..Default::default()
                        }));
                        self.selected_block = Some(self.doc.blocks.len() - 1);
                        self.recompile();
                    }
                });
            });

        // Center panel: Authentic dot-matrix WYSIWYG paper preview
        egui::CentralPanel::default().show(ctx, |ui| {
            self.preview.show(ui, &self.compiled);
        });

        // Symbol picker popup
        if let Some((block_idx, ch)) = show_symbol_picker_window(
            ctx,
            &mut self.symbol_picker_target,
            self.profile.codepage,
            &self.doc.custom_chars,
        ) {
            if let Some(DocumentBlock::Text(tb)) = self.doc.blocks.get_mut(block_idx) {
                tb.text.push(ch);
                self.recompile();
            }
        }
    }
}
