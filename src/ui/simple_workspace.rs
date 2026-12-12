use eframe::egui;

use crate::document::model::{
    DividerBlock, DividerStyle, Document, DocumentBlock, MathBlock, TextAlign, TextBlock, TextStyle,
};
use crate::document::profile::PrinterProfile;

#[derive(Default)]
pub struct SimpleWorkspaceEvents {
    pub changed: bool,
    pub request_add_image: bool,
    pub request_print: bool,
    pub switch_to_advanced: bool,
}

/// Clean, low-clutter "Eenvoudig" workspace for quick notes, announcements, images, and formulas.
/// Operates directly on the shared `Document` so switching to "Geavanceerd" preserves everything.
pub fn show_simple_workspace(
    ui: &mut egui::Ui,
    doc: &mut Document,
    profile: &PrinterProfile,
) -> SimpleWorkspaceEvents {
    let mut events = SimpleWorkspaceEvents::default();

    ui.heading("Snel afdrukken");
    ui.weak("Typ direct een kop en bericht, of voeg een afbeelding of formule toe. Voor volledige controle schakel je naar 'Geavanceerd'.");
    ui.add_space(6.0);

    // Ensure at least one text block exists to edit comfortably
    if doc.blocks.is_empty() {
        doc.blocks.push(DocumentBlock::Text(TextBlock {
            text: String::new(),
            ..Default::default()
        }));
    }

    egui::ScrollArea::vertical()
        .id_salt("simple_workspace_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Document title
            ui.label(egui::RichText::new("Documentnaam").strong());
            if ui
                .add(egui::TextEdit::singleline(&mut doc.title).desired_width(f32::INFINITY))
                .changed()
            {
                events.changed = true;
            }

            ui.add_space(10.0);

            // Render simplified editors for the blocks currently in the document
            let mut remove_idx: Option<usize> = None;
            let count = doc.blocks.len();

            for idx in 0..count {
                ui.push_id(("simple_block", idx), |ui| {
                    egui::Frame::group(ui.style())
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| match &mut doc.blocks[idx] {
                            DocumentBlock::Text(tb) => {
                                ui.horizontal(|ui| {
                                    ui.strong(format!("Tekst #{}", idx + 1));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if count > 1 && ui.small_button("Verwijder").clicked() {
                                                remove_idx = Some(idx);
                                            }
                                        },
                                    );
                                });
                                if ui
                                    .add(
                                        egui::TextEdit::multiline(&mut tb.text)
                                            .desired_rows(3)
                                            .desired_width(f32::INFINITY)
                                            .hint_text("Typ hier je tekst..."),
                                    )
                                    .changed()
                                {
                                    events.changed = true;
                                }
                                ui.horizontal_wrapped(|ui| {
                                    let is_heading = tb.style.double_width && tb.style.emphasized;
                                    if ui
                                        .selectable_label(is_heading, "Grote kop")
                                        .clicked()
                                    {
                                        tb.style.double_width = !is_heading;
                                        tb.style.emphasized = !is_heading;
                                        if tb.style.double_width {
                                            tb.align = TextAlign::Center;
                                        }
                                        events.changed = true;
                                    }
                                    if ui
                                        .selectable_label(tb.style.emphasized, "Vet")
                                        .clicked()
                                    {
                                        tb.style.emphasized = !tb.style.emphasized;
                                        events.changed = true;
                                    }
                                    if ui
                                        .selectable_label(tb.style.underline, "Onderstreept")
                                        .clicked()
                                    {
                                        tb.style.underline = !tb.style.underline;
                                        if tb.style.underline {
                                            tb.style.highlighted = false;
                                        }
                                        events.changed = true;
                                    }
                                    ui.separator();
                                    for a in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
                                        if ui
                                            .selectable_label(tb.align == a, a.label_nl())
                                            .clicked()
                                        {
                                            tb.align = a;
                                            events.changed = true;
                                        }
                                    }
                                });
                            }
                            DocumentBlock::KeyValue(kv) => {
                                ui.horizontal(|ui| {
                                    ui.strong("Artikelregel");
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Verwijder").clicked() {
                                                remove_idx = Some(idx);
                                            }
                                        },
                                    );
                                });
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut kv.left)
                                                .hint_text("Omschrijving")
                                                .desired_width(180.0),
                                        )
                                        .changed()
                                    {
                                        events.changed = true;
                                    }
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut kv.right)
                                                .hint_text("Prijs / waarde")
                                                .desired_width(100.0),
                                        )
                                        .changed()
                                    {
                                        events.changed = true;
                                    }
                                });
                            }
                            DocumentBlock::Image(img) => {
                                ui.horizontal(|ui| {
                                    ui.strong(format!("Afbeelding: {}", img.name));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Verwijder").clicked() {
                                                remove_idx = Some(idx);
                                            }
                                        },
                                    );
                                });
                                let max_w = img.options.density.max_width();
                                ui.horizontal(|ui| {
                                    ui.label("Breedte:");
                                    if ui
                                        .add(
                                            egui::Slider::new(
                                                &mut img.options.width_dots,
                                                32..=max_w,
                                            )
                                            .suffix(" dots"),
                                        )
                                        .changed()
                                    {
                                        events.changed = true;
                                    }
                                });
                            }
                            DocumentBlock::Math(mb) => {
                                ui.horizontal(|ui| {
                                    ui.strong(format!("Formule ({})", mb.syntax.label_nl()));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Verwijder").clicked() {
                                                remove_idx = Some(idx);
                                            }
                                        },
                                    );
                                });
                                if ui
                                    .add(
                                        egui::TextEdit::multiline(&mut mb.formula)
                                            .font(egui::TextStyle::Monospace)
                                            .desired_rows(2)
                                            .desired_width(f32::INFINITY),
                                    )
                                    .changed()
                                {
                                    events.changed = true;
                                }
                            }
                            other => {
                                ui.horizontal(|ui| {
                                    ui.weak(format!(
                                        "{} (bewerk in 'Geavanceerd')",
                                        other.title_nl()
                                    ));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Verwijder").clicked() {
                                                remove_idx = Some(idx);
                                            }
                                            if ui.small_button("Geavanceerd").clicked() {
                                                events.switch_to_advanced = true;
                                            }
                                        },
                                    );
                                });
                            }
                        });
                });
                ui.add_space(6.0);
            }

            if let Some(i) = remove_idx {
                doc.blocks.remove(i);
                events.changed = true;
            }

            ui.add_space(4.0);
            ui.label(egui::RichText::new("Toevoegen:").strong());
            ui.horizontal_wrapped(|ui| {
                if ui.button("+ Tekst").clicked() {
                    doc.blocks.push(DocumentBlock::Text(TextBlock {
                        text: String::new(),
                        style: TextStyle::default(),
                        ..Default::default()
                    }));
                    events.changed = true;
                }
                if ui.button("+ Afbeelding").clicked() {
                    events.request_add_image = true;
                }
                if ui.button("+ Formule").clicked() {
                    doc.blocks.push(DocumentBlock::Math(MathBlock::with_syntax(
                        profile.default_math_syntax,
                    )));
                    events.changed = true;
                }
                if ui.button("+ Lijn").clicked() {
                    doc.blocks
                        .push(DocumentBlock::Divider(DividerBlock {
                            style: DividerStyle::Dashed,
                            emphasized: false,
                        }));
                    events.changed = true;
                }
            });

            ui.add_space(14.0);
            let print_btn = egui::Button::new(
                egui::RichText::new("Nu afdrukken (Ctrl+P)").strong(),
            )
            .min_size(egui::vec2(ui.available_width(), 38.0));
            if ui.add(print_btn).clicked() {
                events.request_print = true;
            }
        });

    events
}
