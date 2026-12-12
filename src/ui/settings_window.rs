use eframe::egui;

use crate::document::profile::{FeedMechanism, LineSpacing, PrinterProfile};
use crate::protocol::codepage::CodePage;
use crate::protocol::commands::InternationalCharset;
use crate::protocol::math::MathSyntax;

/// Modal window for configuring Star SP300 hardware capabilities and DIP-switch settings.
/// Everything can be updated later once the user inspects their exact SP300 model.
pub fn show_settings_window(
    ctx: &egui::Context,
    open: &mut bool,
    profile: &mut PrinterProfile,
) -> bool {
    let mut changed = false;

    egui::Window::new("Printerinstellingen (Star SP300 Profiel)")
        .open(open)
        .resizable(true)
        .default_width(430.0)
        .show(ctx, |ui| {
            ui.weak("Pas deze instellingen aan op basis van de DIP-switches en opties van uw SP300.");
            ui.separator();

            egui::Grid::new("profile_settings_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Tekentabel (DIP SW2):");
                    egui::ComboBox::from_id_salt("prof_codepage")
                        .selected_text(profile.codepage.label_nl())
                        .show_ui(ui, |ui| {
                            for cp in CodePage::ALL {
                                if ui
                                    .selectable_value(&mut profile.codepage, cp, cp.label_nl())
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();

                    ui.label("Internationale set (ESC R):");
                    egui::ComboBox::from_id_salt("prof_intl")
                        .selected_text(profile.international_charset.label_nl())
                        .show_ui(ui, |ui| {
                            for cs in InternationalCharset::ALL {
                                if ui
                                    .selectable_value(
                                        &mut profile.international_charset,
                                        cs,
                                        cs.label_nl(),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();

                    ui.label("Kolommen (7×9 basis):");
                    if ui
                        .add(egui::Slider::new(&mut profile.columns_7x9, 24..=42).suffix(" kol."))
                        .changed()
                    {
                        changed = true;
                    }
                    ui.end_row();

                    ui.label("Papierinvoer:");
                    egui::ComboBox::from_id_salt("prof_feed")
                        .selected_text(profile.feed_mechanism.label_nl())
                        .show_ui(ui, |ui| {
                            for fm in [FeedMechanism::Friction, FeedMechanism::Sprocket] {
                                if ui
                                    .selectable_value(&mut profile.feed_mechanism, fm, fm.label_nl())
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();

                    ui.label("Standaard regelafstand:");
                    egui::ComboBox::from_id_salt("prof_spacing")
                        .selected_text(profile.default_line_spacing.label_nl())
                        .show_ui(ui, |ui| {
                            for sp in [
                                LineSpacing::OneSixth,
                                LineSpacing::OneEighth,
                                LineSpacing::OneTwelfth,
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut profile.default_line_spacing,
                                        sp,
                                        sp.label_nl(),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();

                    ui.label("Doorvoer na afdrukken:");
                    if ui
                        .add(
                            egui::Slider::new(&mut profile.end_feed_lines, 0..=12)
                                .suffix(" regels"),
                        )
                        .on_hover_text("Extra lege regels aan het einde zodat de bon voorbij de scheurrand komt.")
                        .changed()
                    {
                        changed = true;
                    }
                    ui.end_row();

                    ui.label("Standaard formule-syntaxis:");
                    ui.horizontal(|ui| {
                        for s in [MathSyntax::Typst, MathSyntax::Latex] {
                            if ui
                                .selectable_value(
                                    &mut profile.default_math_syntax,
                                    s,
                                    s.label_nl(),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
                    ui.end_row();
                });

            ui.separator();
            ui.label(egui::RichText::new("Hardware-opties").strong());

            if ui
                .checkbox(&mut profile.has_auto_cutter, "Auto-cutter aanwezig (ESC d)")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(
                    &mut profile.has_cash_drawer,
                    "Kassalade aangesloten (<BEL> / <SUB>)",
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(
                    &mut profile.has_validation,
                    "Validatie-invoer aanwezig (SP312F / SP317F)",
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(
                    &mut profile.unidirectional_for_graphics,
                    "Altijd unidirectioneel printen voor afbeeldingen (ESC U 1)",
                )
                .changed()
            {
                changed = true;
            }
        });

    changed
}
