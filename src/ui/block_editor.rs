use eframe::egui;

use crate::document::model::{
    DividerBlock, DividerStyle, Document, DocumentBlock, KeyValueBlock, MathBlock, PrinterAction,
    TextAlign, TextBlock,
};
use crate::document::profile::{LineSpacing, PrinterProfile};
use crate::document::rules::{StyleToggle, conflict_hint_nl, enforce_text_block_rules};
use crate::protocol::commands::FontKind;
use crate::protocol::math::MathSyntax;

/// Result of rendering the block editor panel for one frame.
#[derive(Default)]
pub struct BlockEditorEvents {
    pub changed: bool,
    pub request_add_image: bool,
    pub request_symbol_picker_for_block: Option<usize>,
}

/// Render the left-side Dutch block-based WYSIWYG document editor.
pub fn show_block_editor(
    ui: &mut egui::Ui,
    doc: &mut Document,
    profile: &PrinterProfile,
    selected_block: &mut Option<usize>,
) -> BlockEditorEvents {
    let mut events = BlockEditorEvents::default();

    ui.heading("Documentopbouw");
    ui.horizontal(|ui| {
        ui.label("Titel:");
        if ui.text_edit_singleline(&mut doc.title).changed() {
            events.changed = true;
        }
    });

    ui.add_space(4.0);
    ui.label(egui::RichText::new("Blok toevoegen:").strong());
    ui.horizontal_wrapped(|ui| {
        if ui.button("+ Tekst").clicked() {
            doc.blocks.push(DocumentBlock::Text(TextBlock::default()));
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        if ui.button("+ Artikel (L+R)").clicked() {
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
        if ui.button("+ Scheidingslijn").clicked() {
            doc.blocks
                .push(DocumentBlock::Divider(DividerBlock::default()));
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        if ui.button("+ Witruimte").clicked() {
            doc.blocks.push(DocumentBlock::Feed { lines: 2 });
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        if ui.button("+ Regelafstand").clicked() {
            doc.blocks.push(DocumentBlock::LineSpacing {
                spacing: LineSpacing::OneSixth,
            });
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        if ui.button("+ Marges").clicked() {
            doc.blocks.push(DocumentBlock::Margins {
                left: 0,
                right: profile.columns_7x9 as u8,
            });
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
        if ui.button("+ Actie").clicked() {
            doc.blocks.push(DocumentBlock::Action {
                action: PrinterAction::Buzzer,
            });
            *selected_block = Some(doc.blocks.len() - 1);
            events.changed = true;
        }
    });

    ui.separator();

    let mut move_up: Option<usize> = None;
    let mut move_down: Option<usize> = None;
    let mut duplicate_idx: Option<usize> = None;
    let mut delete_idx: Option<usize> = None;

    let block_count = doc.blocks.len();

    egui::ScrollArea::vertical()
        .id_salt("block_editor_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if doc.blocks.is_empty() {
                ui.weak("Nog geen blokken. Klik hierboven om een tekst- of afbeeldingsblok toe te voegen.");
            }

            for idx in 0..block_count {
                let is_selected = *selected_block == Some(idx);
                let frame = egui::Frame::group(ui.style())
                    .fill(if is_selected {
                        ui.visuals().selection.bg_fill.linear_multiply(0.18)
                    } else {
                        ui.visuals().faint_bg_color
                    })
                    .stroke(if is_selected {
                        egui::Stroke::new(1.5_f32, ui.visuals().selection.bg_fill)
                    } else {
                        ui.visuals().widgets.noninteractive.bg_stroke
                    });

                ui.push_id(("block_card", idx), |ui| {
                frame.show(ui, |ui| {
                    // Block header row
                    ui.horizontal(|ui| {
                        let header_label =
                            format!("#{} — {}", idx + 1, doc.blocks[idx].title_nl());
                        if ui
                            .selectable_label(is_selected, egui::RichText::new(header_label).strong())
                            .clicked()
                        {
                            *selected_block = Some(idx);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").on_hover_text("Verwijderen").clicked() {
                                delete_idx = Some(idx);
                            }
                            if ui.small_button("Kopie").on_hover_text("Dupliceren").clicked() {
                                duplicate_idx = Some(idx);
                            }
                            if ui
                                .add_enabled(idx + 1 < block_count, egui::Button::new("↓").small())
                                .on_hover_text("Omlaag verplaatsen")
                                .clicked()
                            {
                                move_down = Some(idx);
                            }
                            if ui
                                .add_enabled(idx > 0, egui::Button::new("↑").small())
                                .on_hover_text("Omhoog verplaatsen")
                                .clicked()
                            {
                                move_up = Some(idx);
                            }
                        });
                    });

                    ui.add_space(2.0);

                    // Block body editor
                    match &mut doc.blocks[idx] {
                        DocumentBlock::Text(tb) => {
                            if edit_text_block(ui, idx, tb, &mut events) {
                                events.changed = true;
                            }
                        }
                        DocumentBlock::KeyValue(kv) => {
                            ui.horizontal(|ui| {
                                ui.label("Links:");
                                if ui.text_edit_singleline(&mut kv.left).changed() {
                                    events.changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Rechts:");
                                if ui.text_edit_singleline(&mut kv.right).changed() {
                                    events.changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Opvulteken:");
                                for (label, ch) in [("Spatie", ' '), ("Punt (.)", '.'), ("Streep (-)", '-')] {
                                    if ui.selectable_label(kv.fill_char == ch, label).clicked() {
                                        kv.fill_char = ch;
                                        events.changed = true;
                                    }
                                }
                                if ui.checkbox(&mut kv.emphasized, "Vet").changed() {
                                    events.changed = true;
                                }
                            });
                        }
                        DocumentBlock::Image(img) => {
                            ui.label(
                                egui::RichText::new(format!("Bestand: {}", img.name)).weak(),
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
                        DocumentBlock::Divider(div) => {
                            ui.horizontal(|ui| {
                                ui.label("Stijl:");
                                egui::ComboBox::from_id_salt(("div_style", idx))
                                    .selected_text(div.style.label_nl())
                                    .show_ui(ui, |ui| {
                                        for s in DividerStyle::ALL {
                                            if ui
                                                .selectable_value(&mut div.style, s, s.label_nl())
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
                                            if ui.selectable_label(selected, p.label_nl()).clicked()
                                            {
                                                *spacing = p;
                                                events.changed = true;
                                            }
                                        }
                                    });
                                if let LineSpacing::CustomN72(n) = spacing {
                                    if ui
                                        .add(egui::DragValue::new(n).range(1..=85).suffix("/72\""))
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
                                    .add(egui::DragValue::new(left).range(0..=max_c.saturating_sub(2)))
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
                                                .selectable_value(action, c.clone(), c.label_nl())
                                                .changed()
                                            {
                                                events.changed = true;
                                            }
                                        }
                                    });
                            });
                        }
                    }
                });
                });
                ui.add_space(4.0);
            }
        });

    // Apply list mutations safely after iteration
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
        *selected_block = None;
        events.changed = true;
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
            .desired_rows(2)
            .desired_width(f32::INFINITY)
            .hint_text("Typ hier uw tekst..."),
    );
    if edit_resp.changed() {
        changed = true;
    }

    // Font + Alignment + Symbol picker row
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt(("font", idx))
            .selected_text(tb.font.label_nl())
            .width(155.0)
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
        for a in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
            if ui
                .selectable_label(img.options.align == a, a.label_nl())
                .clicked()
            {
                img.options.align = a;
                changed = true;
            }
        }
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

    changed
}

fn edit_math_block(ui: &mut egui::Ui, idx: usize, mb: &mut MathBlock) -> bool {
    use crate::protocol::graphics::{DitherAlgorithm, GraphicsDensity};

    let mut changed = false;

    // Syntax selector (LaTeX / Typst) + example presets + Render button
    ui.horizontal_wrapped(|ui| {
        ui.label("Syntaxis:");
        for s in [MathSyntax::Latex, MathSyntax::Typst] {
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
            .on_hover_text("Formule direct opnieuw renderen (gebeurt ook zodra je buiten het tekstvak klikt)")
            .clicked()
        {
            changed = true;
        }
    });

    // Monospace formula input — background worker renders asynchronously so typing stays instant
    let resp = ui.add(
        egui::TextEdit::multiline(&mut mb.formula)
            .font(egui::TextStyle::Monospace)
            .desired_rows(2)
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
