use std::time::{Duration, Instant};

use eframe::egui;

use crate::document::compiler::{CompiledDocument, compile_document, format_paper_length_nl};
use crate::document::model::{
    Document, DocumentBlock, ImageBlock, MarkdownBlock, TextAlign, TextBlock, TextStyle,
};
use crate::document::profile::PrinterProfile;
use crate::document::templates::{
    demo_test_image_block, template_banner, template_kassabon, template_readme, template_stijltest,
    template_sudoku,
};

use super::block_editor::show_block_editor;
use super::custom_char_editor::{CustomCharEditorState, show_custom_char_editor};
use super::file_dialog::{pick_open_file, pick_save_file};
use super::inspector::{InspectorCache, InspectorTab, show_inspector_panel};
use super::preview::PreviewState;
use super::printer_panel::{PrinterPanelState, show_printer_panel};
use super::settings_window::show_settings_window;
use super::symbol_picker::show_symbol_picker_window;
use super::theme::{UiPreferences, apply_accessible_style};
use super::worker::PreviewWorker;

/// Debounce delay before dispatching a background preview re-render while typing.
const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(140);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RightTab {
    #[default]
    Printer,
    CustomChars,
    Inspector,
}

/// Top-level workspace: the WYSIWYG document editor or the one-click Puzzels tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Workspace {
    #[default]
    Editor,
    Puzzles,
}

/// Optional CLI launch parameters (e.g. automated clean window screenshots for docs).
#[derive(Debug, Clone, Default)]
pub struct StartupOptions {
    pub initial_template: Option<String>,
    pub initial_tab: Option<RightTab>,
    pub initial_block: Option<usize>,
    pub hide_tools: bool,
    pub initial_workspace: Option<Workspace>,
    pub screenshot_path: Option<std::path::PathBuf>,
}

pub struct BonnenPrinterApp {
    pub ui_prefs: UiPreferences,
    style_dirty: bool,

    pub doc: Document,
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
    workspace: Workspace,
    puzzle_tab: crate::ui::puzzle_tab::PuzzleTabState,
    settings_open: bool,
    pub status_message: String,
    puzzle_thumbs: crate::ui::puzzle_picker::ThumbCache,
    puzzle_picker_target: Option<usize>,
    puzzle_modal_filter: crate::ui::puzzle_picker::PuzzlePickerFilter,

    // Async background preview worker state
    worker: PreviewWorker,
    pending_revision: u64,
    dispatched_revision: u64,
    completed_revision: u64,
    dirty_since: Option<Instant>,

    // Optional automated screenshot capture
    screenshot_path: Option<std::path::PathBuf>,
    screenshot_requested: bool,
    frames_after_ready: u32,
}

impl BonnenPrinterApp {
    pub fn new(cc: &eframe::CreationContext<'_>, startup: StartupOptions) -> Self {
        install_system_fallback_fonts(&cc.egui_ctx);
        let mut ui_prefs = UiPreferences::default();
        if startup.hide_tools {
            ui_prefs.show_tools_panel = false;
        }
        apply_accessible_style(&cc.egui_ctx, &ui_prefs);

        let doc = match startup.initial_template.as_deref() {
            Some("stijltest") => template_stijltest(),
            Some("kassabon") => template_kassabon(),
            Some("banner") => template_banner(),
            Some("sudoku") => template_sudoku(),
            Some("readme") => template_readme(),
            _ => Document::default(),
        };
        let profile = PrinterProfile::default();
        let compiled = CompiledDocument {
            commands: Vec::new(),
            bytes: Vec::new(),
            warnings: Vec::new(),
            estimated_length_cm: 0.0,
        };
        let worker = PreviewWorker::spawn(cc.egui_ctx.clone());
        worker.submit(1, doc.clone(), profile.clone());

        let selected_block = startup
            .initial_block
            .filter(|&i| i < doc.blocks.len())
            .or_else(|| if doc.blocks.is_empty() { None } else { Some(0) });

        Self {
            ui_prefs,
            style_dirty: false,
            doc,
            profile,
            compiled,
            selected_block,
            preview: PreviewState::default(),
            custom_char_state: CustomCharEditorState::default(),
            symbol_picker_target: None,
            printer_state: PrinterPanelState::default(),
            inspector_tab: InspectorTab::default(),
            inspector_cache: InspectorCache::default(),
            right_tab: startup.initial_tab.unwrap_or(RightTab::Printer),
            workspace: startup.initial_workspace.unwrap_or(Workspace::Editor),
            puzzle_tab: Default::default(),
            puzzle_thumbs: Default::default(),
            puzzle_picker_target: None,
            puzzle_modal_filter: Default::default(),
            settings_open: false,
            status_message: "Gereed — verbonden met Virtuele SP300 (testmodus).".into(),
            worker,
            pending_revision: 1,
            dispatched_revision: 1,
            completed_revision: 0,
            dirty_since: None,
            screenshot_path: startup.screenshot_path,
            screenshot_requested: false,
            frames_after_ready: 0,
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
        self.worker
            .submit(self.pending_revision, self.doc.clone(), self.profile.clone());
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

    /// Compile fresh for actual printing (always includes real Sudoku grids, even if hidden in preview),
    /// send to printer, and auto-regenerate any Sudoku blocks that don't have `fixed_seed` enabled.
    fn handle_print(&mut self) {
        let print_compiled = compile_document(&self.doc, &self.profile);
        match self.printer_state.send_bytes(&print_compiled.bytes) {
            Ok(msg) => {
                let mut regenerated = 0usize;
                for block in &mut self.doc.blocks {
                    match block {
                        DocumentBlock::Puzzle(pb) if !pb.fixed_seed => {
                            pb.regenerate();
                            regenerated += 1;
                        }
                        DocumentBlock::Sudoku(sb) if !sb.fixed_seed => {
                            sb.regenerate();
                            regenerated += 1;
                        }
                        DocumentBlock::Suguru(sg) if !sg.fixed_seed => {
                            sg.regenerate();
                            regenerated += 1;
                        }
                        DocumentBlock::Nonogram(ng) if !ng.fixed_seed => {
                            ng.regenerate();
                            regenerated += 1;
                        }
                        _ => {}
                    }
                }
                if regenerated > 0 {
                    self.dispatch_recompile_now();
                    self.status_message = format!(
                        "{msg} ({regenerated} puzzel(s) automatisch vernieuwd voor volgende afdruk.)"
                    );
                } else {
                    self.status_message = msg;
                }
            }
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
        let print_compiled = compile_document(&self.doc, &self.profile);
        if let Some(path) = pick_save_file("Ruwe SP300-bytes exporteren", "bon.prn") {
            match std::fs::write(&path, &print_compiled.bytes) {
                Ok(()) => {
                    self.status_message = format!(
                        "Geëxporteerd: {} ({} bytes)",
                        path.display(),
                        print_compiled.bytes.len()
                    );
                }
                Err(e) => {
                    self.status_message = format!("Exporteren mislukt: {e}");
                }
            }
        }
    }

    /// Compile the document exactly as for printing, but render it through the
    /// simulator and save the paper strip as a PNG instead of printing.
    fn handle_export_png(&mut self) {
        let print_compiled = compile_document(&self.doc, &self.profile);
        if let Some(res) = crate::ui::png_export::export_png(
            &print_compiled,
            &self.profile,
            "Exporteer als PNG",
            "bon.png",
        ) {
            match res {
                Ok(msg) => self.status_message = msg,
                Err(e) => self.status_message = e,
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
            self.load_template(Document::empty(), "Leeg document");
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
                    result.truncated,
                );
            }
        }

        // 2. Dispatch debounced preview update when typing pauses briefly
        if let Some(since) = self.dirty_since {
            let elapsed = since.elapsed();
            if elapsed >= PREVIEW_DEBOUNCE {
                self.dirty_since = None;
                self.dispatched_revision = self.pending_revision;
                self.worker.submit(
                    self.pending_revision,
                    self.doc.clone(),
                    self.profile.clone(),
                );
            } else {
                ctx.request_repaint_after(PREVIEW_DEBOUNCE - elapsed);
            }
        }

        let is_updating = self.completed_revision < self.pending_revision;

        // Top header bar
        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("Bonnen-printer").heading().strong());
                    ui.separator();
                    ui.selectable_value(&mut self.workspace, Workspace::Editor, "Editor");
                    ui.selectable_value(&mut self.workspace, Workspace::Puzzles, "Puzzels");
                    ui.separator();

                    ui.menu_button("Bestand ▾", |ui| {
                        if ui.button("Nieuw (Ctrl+N)").clicked() {
                            self.load_template(Document::empty(), "Leeg document");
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
                        if ui.button("Importeer Markdown / TXT...").clicked() {
                            if let Some(path) = pick_open_file(
                                "Markdown of tekstbestand importeren",
                                "Markdown / Tekst",
                                &["md", "markdown", "txt"],
                            ) {
                                match std::fs::read_to_string(&path) {
                                    Ok(source) => {
                                        let name = path
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_else(|| "bestand.md".into());
                                        self.doc.blocks.push(DocumentBlock::Markdown(
                                            MarkdownBlock {
                                                name: name.clone(),
                                                source,
                                                ..Default::default()
                                            },
                                        ));
                                        self.selected_block = Some(self.doc.blocks.len() - 1);
                                        self.dispatch_recompile_now();
                                        self.status_message =
                                            format!("Geïmporteerd als blok: {name}");
                                    }
                                    Err(e) => {
                                        self.status_message = format!("Importeren mislukt: {e}");
                                    }
                                }
                            }
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Exporteer ruwe bytes (.prn)").clicked() {
                            self.handle_export_raw();
                            ui.close_menu();
                        }
                        if ui.button("Exporteer als PNG...").clicked() {
                            self.handle_export_png();
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Sjablonen ▾", |ui| {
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
                        if ui.button("Sudoku-puzzel (met tekst)").clicked() {
                            self.load_template(template_sudoku(), "Sudoku-puzzel");
                            ui.close_menu();
                        }
                        if ui.button("README.md (Markdown)").clicked() {
                            self.load_template(template_readme(), "README.md");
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

                    ui.menu_button("Weergave ▾", |ui| {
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
                    if ui
                        .button("PNG")
                        .on_hover_text("Document als PNG-afbeelding exporteren (i.p.v. afdrukken)")
                        .clicked()
                    {
                        self.handle_export_png();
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
                        "Papierlengte: {} | {} blokken | {} bytes | {}",
                        format_paper_length_nl(self.compiled.estimated_length_cm),
                        self.doc.blocks.len(),
                        self.compiled.bytes.len(),
                        self.profile.codepage.label_nl()
                    ));
                });
            });

        // Left panel: Block editor (Editor workspace only)
        if self.workspace == Workspace::Editor {
        egui::SidePanel::left("block_editor_panel")
            .default_width(430.0)
            .min_width(340.0)
            .max_width(560.0)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                let events = show_block_editor(
                    ui,
                    &mut self.doc,
                    &self.profile,
                    &mut self.selected_block,
                    &mut self.puzzle_thumbs,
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
                if let Some(target) = events.request_puzzle_picker_for_block {
                    self.puzzle_picker_target = Some(target);
                }
            });
        }

        // Right panel: Optional collapsible tools drawer (Printer / Eigen Tekens / Inspector)
        if self.ui_prefs.show_tools_panel && self.workspace == Workspace::Editor {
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

        // Right panel in Puzzels workspace: Selected puzzle inspector & Print/PNG/Editor actions
        if self.workspace == Workspace::Puzzles {
            egui::SidePanel::right("puzzle_inspector_panel")
                .default_width(400.0)
                .min_width(330.0)
                .max_width(500.0)
                .frame(
                    egui::Frame::side_top_panel(&ctx.style())
                        .inner_margin(egui::Margin::same(12)),
                )
                .show(ctx, |ui| {
                    if let crate::ui::puzzle_tab::PuzzleTabAction::AddToEditor(pb) =
                        crate::ui::puzzle_tab::show_puzzle_inspector(
                            ui,
                            &mut self.puzzle_tab,
                            &mut self.puzzle_thumbs,
                            &self.profile,
                            &mut self.printer_state,
                            &mut self.status_message,
                        )
                    {
                        let label = pb.kind.label();
                        self.doc.blocks.push(DocumentBlock::Puzzle(pb));
                        self.selected_block = Some(self.doc.blocks.len() - 1);
                        self.workspace = Workspace::Editor;
                        self.dispatch_recompile_now();
                        self.status_message =
                            format!("Puzzel '{label}' toegevoegd aan het Editor-document.");
                    }
                });
        }

        // Center panel: WYSIWYG paper preview (Editor) or visual Puzzels catalog
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| match self.workspace {
                Workspace::Editor => {
                    self.preview.show(ui, &self.compiled, is_updating);
                }
                Workspace::Puzzles => {
                    crate::ui::puzzle_tab::show_puzzle_catalog(
                        ui,
                        &mut self.puzzle_tab,
                        &mut self.puzzle_thumbs,
                    );
                }
            });

        // Modal windows
        if show_settings_window(ctx, &mut self.settings_open, &mut self.profile) {
            self.schedule_recompile();
        }

        if let Some(target_idx) = self.puzzle_picker_target {
            let mut open = true;
            if let Some(DocumentBlock::Puzzle(pb)) = self.doc.blocks.get_mut(target_idx) {
                if crate::ui::puzzle_picker::show_puzzle_picker_modal(
                    ctx,
                    &mut open,
                    &mut self.puzzle_thumbs,
                    &mut pb.kind,
                    &mut self.puzzle_modal_filter,
                ) {
                    pb.size = 0;
                    if !pb.fixed_seed {
                        pb.regenerate();
                    }
                    self.schedule_recompile();
                }
            } else {
                open = false;
            }
            if !open {
                self.puzzle_picker_target = None;
            }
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

        // Handle automated window screenshot capture if launched with `--screenshot`
        if let Some(out_path) = self.screenshot_path.clone() {
            // Check if egui delivered the screenshot image
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|ev| {
                    if let egui::Event::Screenshot { image, .. } = ev {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });

            if let Some(color_img) = captured {
                let [w, h] = color_img.size;
                let mut rgba = Vec::with_capacity(w * h * 4);
                for px in &color_img.pixels {
                    rgba.extend_from_slice(&px.to_array());
                }
                if let Some(parent) = out_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                    let _ = buf.save(&out_path);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if self.completed_revision >= self.pending_revision {
                self.frames_after_ready += 1;
                if self.frames_after_ready >= 12 && !self.screenshot_requested {
                    self.screenshot_requested = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                }
                ctx.request_repaint();
            } else {
                ctx.request_repaint();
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
