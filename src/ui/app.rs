use std::time::{Duration, Instant};

use eframe::egui;

use crate::document::compiler::{CompiledDocument, compile_document};
use crate::document::model::{Document, DocumentBlock, ImageBlock, TextAlign, TextBlock, TextStyle};
use crate::document::profile::PrinterProfile;
use crate::document::templates::{
    demo_test_image_block, template_banner, template_kassabon, template_stijltest,
};

use super::block_editor::show_block_editor;
use super::custom_char_editor::{CustomCharEditorState, show_custom_char_editor};
use super::file_dialog::{pick_open_file, pick_save_file};
use super::inspector::{InspectorCache, InspectorTab, show_inspector_panel};
use super::preview::PreviewState;
use super::printer_panel::{PrinterPanelState, show_printer_panel};
use super::puzzles_workspace::{PuzzlesWorkspaceState, show_puzzles_workspace};
use super::settings_window::show_settings_window;
use super::symbol_picker::show_symbol_picker_window;
use super::theme::{UiPreferences, apply_accessible_style};
use super::worker::PreviewWorker;

/// Debounce delay before dispatching a background preview re-render while typing.
const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(140);

/// Extensible top-level workspaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceId {
    #[default]
    Editor,
    Puzzles,
}

impl WorkspaceId {
    pub const ALL: [WorkspaceId; 2] = [Self::Editor, Self::Puzzles];

    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Editor => "Editor",
            Self::Puzzles => "Puzzels",
        }
    }

    pub fn tooltip_nl(self) -> &'static str {
        match self {
            Self::Editor => "Document- en bonnen-editor met alle Star SP300-stijlen en opties",
            Self::Puzzles => "Genereer en druk puzzels af (zoals Sudoku)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum RightTab {
    #[default]
    Printer,
    CustomChars,
    Inspector,
}

pub struct BonnenPrinterApp {
    pub workspace: WorkspaceId,
    pub ui_prefs: UiPreferences,
    style_dirty: bool,

    pub doc: Document,
    pub puzzles_state: PuzzlesWorkspaceState,
    pub profile: PrinterProfile,
    pub compiled: CompiledDocument,
    pub selected_block: Option<usize>,
    pub preview: PreviewState,
    pub custom_char_state: CustomCharEditorState,
    pub symbol_picker_target: Option<usize>,
    pub printer_state: PrinterPanelState,
    pub inspector_tab: InspectorTab,
    inspector_cache: InspectorCache,
    right_tab: RightTab,
    settings_open: bool,
    pub status_message: String,

    // Async background preview worker state
    worker: PreviewWorker,
    pending_revision: u64,
    dispatched_revision: u64,
    completed_revision: u64,
    dirty_since: Option<Instant>,
}

impl BonnenPrinterApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_system_fallback_fonts(&cc.egui_ctx);
        let ui_prefs = UiPreferences::default();
        apply_accessible_style(&cc.egui_ctx, &ui_prefs);

        let doc = template_kassabon();
        let profile = PrinterProfile::default();
        let compiled = CompiledDocument {
            commands: Vec::new(),
            bytes: Vec::new(),
            warnings: Vec::new(),
        };
        let worker = PreviewWorker::spawn(cc.egui_ctx.clone());
        worker.submit(1, doc.clone(), profile.clone());

        Self {
            workspace: WorkspaceId::Editor,
            ui_prefs,
            style_dirty: false,
            doc,
            puzzles_state: PuzzlesWorkspaceState::default(),
            profile,
            compiled,
            selected_block: Some(0),
            preview: PreviewState::default(),
            custom_char_state: CustomCharEditorState::default(),
            symbol_picker_target: None,
            printer_state: PrinterPanelState::default(),
            inspector_tab: InspectorTab::default(),
            inspector_cache: InspectorCache::default(),
            right_tab: RightTab::Printer,
            settings_open: false,
            status_message: "Gereed — verbonden met Virtuele SP300 (testmodus).".into(),
            worker,
            pending_revision: 1,
            dispatched_revision: 1,
            completed_revision: 0,
            dirty_since: None,
        }
    }

    fn active_doc(&self) -> &Document {
        match self.workspace {
            WorkspaceId::Editor => &self.doc,
            WorkspaceId::Puzzles => &self.puzzles_state.doc,
        }
    }

    pub fn schedule_recompile(&mut self) {
        self.pending_revision += 1;
        self.dirty_since = Some(Instant::now());
    }

    pub fn dispatch_recompile_now(&mut self) {
        self.pending_revision += 1;
        self.dirty_since = None;
        self.dispatched_revision = self.pending_revision;
        let doc = self.active_doc().clone();
        self.worker
            .submit(self.pending_revision, doc, self.profile.clone());
    }

    fn ensure_compiled_fresh(&mut self) {
        if self.completed_revision < self.pending_revision {
            let doc = self.active_doc().clone();
            self.compiled = compile_document(&doc, &self.profile);
            self.completed_revision = self.pending_revision;
            self.dispatched_revision = self.pending_revision;
            self.dirty_since = None;
        }
    }

    fn load_template(&mut self, doc: Document, name: &str) {
        self.doc = doc;
        self.selected_block = if self.doc.blocks.is_empty() {
            None
        } else {
            Some(0)
        };
        self.dispatch_recompile_now();
        self.status_message = format!("Sjabloon '{name}' geladen.");
    }

    fn handle_open(&mut self) {
        if let Some(path) = pick_open_file("Document openen", "Bonnen-document", &["json"]) {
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
                    self.dispatch_recompile_now();
                    self.status_message = format!("Geopend: {}", path.display());
                }
                Err(e) => {
                    self.status_message = format!("Openen mislukt: {e}");
                }
            }
        }
    }

    fn handle_save(&mut self) {
        if let Some(path) = pick_save_file("Document opslaan", "bon.bon.json") {
            match self
                .doc
                .to_json_pretty()
                .map_err(|e| e.to_string())
                .and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()))
            {
                Ok(()) => {
                    self.status_message = format!("Opgeslagen: {}", path.display());
                }
                Err(e) => {
                    self.status_message = format!("Opslaan mislukt: {e}");
                }
            }
        }
    }

    fn handle_print(&mut self) {
        self.ensure_compiled_fresh();
        match self.printer_state.send_bytes(&self.compiled.bytes) {
            Ok(msg) => self.status_message = msg,
            Err(e) => self.status_message = format!("Afdrukfout: {e}"),
        }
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
                            self.dispatch_recompile_now();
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

    fn handle_export_raw(&mut self) {
        self.ensure_compiled_fresh();
        if let Some(path) = pick_save_file("Ruwe SP300-bytes exporteren", "bon.prn") {
            match std::fs::write(&path, &self.compiled.bytes) {
                Ok(()) => {
                    self.status_message = format!(
                        "Geëxporteerd: {} ({} bytes)",
                        path.display(),
                        self.compiled.bytes.len()
                    );
                }
                Err(e) => {
                    self.status_message = format!("Exporteren mislukt: {e}");
                }
            }
        }
    }
}

impl eframe::App for BonnenPrinterApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.style_dirty {
            apply_accessible_style(ctx, &self.ui_prefs);
            self.style_dirty = false;
        }

        // Global keyboard shortcuts (Ctrl+P / S / O / N)
        let (do_print, do_save, do_open, do_new) = ctx.input(|i| {
            let ctrl = i.modifiers.command;
            (
                ctrl && i.key_pressed(egui::Key::P),
                ctrl && i.key_pressed(egui::Key::S),
                ctrl && i.key_pressed(egui::Key::O),
                ctrl && i.key_pressed(egui::Key::N),
            )
        });
        if do_print {
            self.handle_print();
        } else if do_save {
            self.handle_save();
        } else if do_open {
            self.handle_open();
        } else if do_new {
            self.load_template(Document::default(), "Leeg document");
        }

        // 1. Poll completed background render (non-blocking)
        if let Some(result) = self.worker.poll_latest() {
            if result.revision >= self.completed_revision {
                self.completed_revision = result.revision;
                self.compiled = result.compiled;
                self.preview.apply_render(
                    ctx,
                    result.width,
                    result.height,
                    &result.rgba,
                    result.markers,
                );
            }
        }

        // 2. Dispatch debounced preview update when typing pauses briefly
        if let Some(since) = self.dirty_since {
            let elapsed = since.elapsed();
            if elapsed >= PREVIEW_DEBOUNCE {
                self.dirty_since = None;
                self.dispatched_revision = self.pending_revision;
                let doc = self.active_doc().clone();
                self.worker
                    .submit(self.pending_revision, doc, self.profile.clone());
            } else {
                ctx.request_repaint_after(PREVIEW_DEBOUNCE - elapsed);
            }
        }

        let is_updating = self.completed_revision < self.pending_revision;

        // Top header bar: Workspace tabs + clean grouped menus + primary Print CTA
        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("Bonnen-printer").heading().strong());
                    ui.separator();

                    // Prominent workspace switcher
                    for ws in WorkspaceId::ALL {
                        let active = self.workspace == ws;
                        let resp = ui.selectable_label(
                            active,
                            egui::RichText::new(ws.label_nl()).strong(),
                        );
                        if resp.on_hover_text(ws.tooltip_nl()).clicked() && !active {
                            self.workspace = ws;
                            self.dispatch_recompile_now();
                        }
                    }

                    ui.separator();

                    ui.menu_button("Bestand", |ui| {
                        if ui.button("Nieuw (Ctrl+N)").clicked() {
                            self.load_template(Document::default(), "Leeg document");
                            ui.close_menu();
                        }
                        if ui.button("Openen... (Ctrl+O)").clicked() {
                            self.handle_open();
                            ui.close_menu();
                        }
                        if ui.button("Opslaan... (Ctrl+S)").clicked() {
                            self.handle_save();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Exporteer ruwe bytes (.prn)").clicked() {
                            self.handle_export_raw();
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Sjablonen", |ui| {
                        if ui.button("Kassabon (voorbeeld)").clicked() {
                            self.load_template(template_kassabon(), "Kassabon");
                            ui.close_menu();
                        }
                        if ui.button("SP300 Stijltest (alle stijlen + afbeelding)").clicked() {
                            self.load_template(template_stijltest(), "SP300 Stijltest");
                            ui.close_menu();
                        }
                        if ui.button("Melding / Banner").clicked() {
                            self.load_template(template_banner(), "Melding / Banner");
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("+ Voorbeeldafbeelding invoegen").clicked() {
                            self.doc
                                .blocks
                                .push(DocumentBlock::Image(demo_test_image_block()));
                            self.selected_block = Some(self.doc.blocks.len() - 1);
                            self.dispatch_recompile_now();
                            self.status_message = "Voorbeeldafbeelding ingevoegd.".into();
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Weergave", |ui| {
                        if ui
                            .checkbox(&mut self.ui_prefs.dark_mode, "Donkere modus")
                            .changed()
                        {
                            self.style_dirty = true;
                        }
                        if ui
                            .checkbox(&mut self.ui_prefs.high_contrast, "Hoog contrast")
                            .changed()
                        {
                            self.style_dirty = true;
                        }
                        ui.separator();
                        ui.label("Tekstgrootte:");
                        ui.horizontal(|ui| {
                            for (label, scale) in [
                                ("Klein", 0.95_f32),
                                ("Normaal", 1.05_f32),
                                ("Groot", 1.20_f32),
                                ("Extra groot", 1.35_f32),
                            ] {
                                if ui
                                    .selectable_label(
                                        (self.ui_prefs.ui_scale - scale).abs() < 0.02,
                                        label,
                                    )
                                    .clicked()
                                {
                                    self.ui_prefs.ui_scale = scale;
                                    self.style_dirty = true;
                                }
                            }
                        });
                        ui.separator();
                        ui.checkbox(
                            &mut self.ui_prefs.show_tools_panel,
                            "Rechter zijpaneel tonen",
                        );
                    });

                    if ui.button("Instellingen").clicked() {
                        self.settings_open = true;
                    }

                    ui.separator();

                    let panel_label = if self.ui_prefs.show_tools_panel {
                        "Zijpaneel verbergen"
                    } else {
                        "Zijpaneel tonen"
                    };
                    if ui.button(panel_label).clicked() {
                        self.ui_prefs.show_tools_panel = !self.ui_prefs.show_tools_panel;
                    }

                    if ui
                        .button(egui::RichText::new("Afdrukken").strong())
                        .on_hover_text("Document verzenden naar printer (Ctrl+P)")
                        .clicked()
                    {
                        self.handle_print();
                    }
                });
            });

        // Bottom status bar
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(12, 5)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(&self.status_message);
                    ui.separator();
                    ui.weak(format!(
                        "Werkruimte: {} | {} blokken | {} bytes",
                        self.workspace.label_nl(),
                        self.doc.blocks.len(),
                        self.compiled.bytes.len()
                    ));
                });
            });

        // Left panel: Active workspace editor
        egui::SidePanel::left("workspace_editor_panel")
            .default_width(430.0)
            .min_width(340.0)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| match self.workspace {
                WorkspaceId::Editor => {
                    let events = show_block_editor(
                        ui,
                        &mut self.doc,
                        &self.profile,
                        &mut self.selected_block,
                    );
                    if events.changed {
                        self.schedule_recompile();
                    }
                    if events.request_add_image {
                        self.handle_add_image();
                    }
                    if let Some(target) = events.request_symbol_picker_for_block {
                        self.symbol_picker_target = Some(target);
                    }
                }
                WorkspaceId::Puzzles => {
                    let ev = show_puzzles_workspace(ui, &mut self.puzzles_state);
                    if ev.doc_changed {
                        self.dispatch_recompile_now();
                    }
                    if ev.request_print {
                        self.handle_print();
                    }
                    if ev.request_send_to_editor {
                        self.doc
                            .blocks
                            .extend(self.puzzles_state.doc.blocks.clone());
                        self.selected_block = self.doc.blocks.len().checked_sub(1);
                        self.workspace = WorkspaceId::Editor;
                        self.dispatch_recompile_now();
                        self.status_message =
                            "Sudoku toegevoegd aan het Editor-document.".into();
                    }
                }
            });

        // Right panel: Optional collapsible tools drawer (Printer / Eigen Tekens / Inspector)
        if self.ui_prefs.show_tools_panel {
            egui::SidePanel::right("tools_panel")
                .default_width(360.0)
                .min_width(300.0)
                .frame(
                    egui::Frame::side_top_panel(&ctx.style())
                        .inner_margin(egui::Margin::same(12)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.right_tab, RightTab::Printer, "Printer");
                        ui.selectable_value(
                            &mut self.right_tab,
                            RightTab::CustomChars,
                            "Eigen Tekens",
                        );
                        ui.selectable_value(&mut self.right_tab, RightTab::Inspector, "Inspector");
                    });
                    ui.separator();

                    match self.right_tab {
                        RightTab::Printer => {
                            egui::ScrollArea::vertical()
                                .id_salt("printer_panel_scroll")
                                .show(ui, |ui| {
                                    show_printer_panel(ui, &mut self.printer_state, &self.profile);
                                });
                        }
                        RightTab::CustomChars => {
                            egui::ScrollArea::vertical()
                                .id_salt("custom_chars_scroll")
                                .show(ui, |ui| {
                                    let ev = show_custom_char_editor(
                                        ui,
                                        &mut self.doc.custom_chars,
                                        &mut self.custom_char_state,
                                    );
                                    if ev.changed {
                                        self.schedule_recompile();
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
                                        self.dispatch_recompile_now();
                                    }
                                });
                        }
                        RightTab::Inspector => {
                            if show_inspector_panel(
                                ui,
                                &self.compiled.bytes,
                                self.completed_revision,
                                &mut self.inspector_tab,
                                &mut self.inspector_cache,
                            ) {
                                self.handle_export_raw();
                            }
                        }
                    }
                });
        }

        // Center panel: Authentic dot-matrix WYSIWYG paper preview
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                self.preview.show(ui, &self.compiled, is_updating);
            });

        // Modal windows
        if show_settings_window(ctx, &mut self.settings_open, &mut self.profile) {
            self.schedule_recompile();
        }

        if let Some((block_idx, ch)) = show_symbol_picker_window(
            ctx,
            &mut self.symbol_picker_target,
            self.profile.codepage,
            &self.doc.custom_chars,
        ) {
            if let Some(DocumentBlock::Text(tb)) = self.doc.blocks.get_mut(block_idx) {
                tb.text.push(ch);
                self.schedule_recompile();
            }
        }
    }
}

/// Register system Unicode fallback fonts (DejaVu Sans / Mono) so arrows, box-drawing,
/// and special symbols never render as tofu squares (`□`).
fn install_system_fallback_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let proportional_candidates = [
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    ];
    for path in proportional_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "system_dejavu_sans".into(),
                egui::FontData::from_owned(bytes).into(),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push("system_dejavu_sans".into());
            break;
        }
    }

    let mono_candidates = [
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "system_dejavu_mono".into(),
                egui::FontData::from_owned(bytes).into(),
            );
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("system_dejavu_mono".into());
            break;
        }
    }

    ctx.set_fonts(fonts);
}
