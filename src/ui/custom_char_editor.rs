use eframe::egui;

use crate::protocol::custom_chars::{
    CustomGlyph, CustomGlyphBank, MAX_CUSTOM_CHARS, MAX_CUSTOM_CHAR_CODE, MIN_CUSTOM_CHAR_CODE,
};

pub struct CustomCharEditorState {
    pub selected_idx: usize,
    pub new_code: u8,
    pub new_label: String,
    pub error_msg: Option<String>,
}

impl Default for CustomCharEditorState {
    fn default() -> Self {
        Self {
            selected_idx: 0,
            new_code: b'#',
            new_label: "Nieuw teken".into(),
            error_msg: None,
        }
    }
}

pub struct CustomCharEditorEvents {
    pub changed: bool,
    pub insert_char_code: Option<u8>,
}

/// Interactive Dutch 7×9 / 5×9 pixel editor for Star SP300 downloadable characters (`ESC & 0`).
pub fn show_custom_char_editor(
    ui: &mut egui::Ui,
    bank: &mut CustomGlyphBank,
    state: &mut CustomCharEditorState,
) -> CustomCharEditorEvents {
    let mut events = CustomCharEditorEvents {
        changed: false,
        insert_char_code: None,
    };

    ui.heading("Eigen tekens (ESC & 0)");
    ui.weak(format!(
        "Gebruikt: {} / {} slots in printer-RAM.",
        bank.glyphs.len(),
        MAX_CUSTOM_CHARS
    ));

    ui.add_space(4.0);

    // Add new custom character row
    ui.horizontal(|ui| {
        ui.label("Teken:");
        let mut ch_str = (state.new_code as char).to_string();
        if ui
            .add(egui::TextEdit::singleline(&mut ch_str).desired_width(28.0))
            .changed()
        {
            if let Some(c) = ch_str.chars().next() {
                if c.is_ascii() {
                    let b = c as u8;
                    if (MIN_CUSTOM_CHAR_CODE..=MAX_CUSTOM_CHAR_CODE).contains(&b) {
                        state.new_code = b;
                    }
                }
            }
        }
        ui.add(egui::TextEdit::singleline(&mut state.new_label).desired_width(110.0));
        if ui
            .add_enabled(
                bank.glyphs.len() < MAX_CUSTOM_CHARS,
                egui::Button::new("+ Toevoegen"),
            )
            .clicked()
        {
            match bank.add_glyph(CustomGlyph::new(state.new_code, state.new_label.clone())) {
                Ok(()) => {
                    state.error_msg = None;
                    if let Some(pos) = bank.glyphs.iter().position(|g| g.code == state.new_code) {
                        state.selected_idx = pos;
                    }
                    // Advance suggested ASCII slot
                    state.new_code = (state.new_code + 1).min(MAX_CUSTOM_CHAR_CODE);
                    events.changed = true;
                }
                Err(e) => {
                    state.error_msg = Some(e.into());
                }
            }
        }
    });

    if let Some(err) = &state.error_msg {
        ui.colored_label(egui::Color32::from_rgb(240, 110, 100), err);
    }

    ui.separator();

    if bank.glyphs.is_empty() {
        ui.weak("Nog geen eigen tekens gedefinieerd.");
        return events;
    }

    if state.selected_idx >= bank.glyphs.len() {
        state.selected_idx = bank.glyphs.len() - 1;
    }

    // Slot selector pills
    let mut delete_selected = false;
    ui.horizontal_wrapped(|ui| {
        for (i, g) in bank.glyphs.iter().enumerate() {
            let label = format!("'{}' (0x{:02X}) {}", g.code as char, g.code, g.label);
            if ui.selectable_label(state.selected_idx == i, label).clicked() {
                state.selected_idx = i;
            }
        }
    });

    ui.add_space(6.0);

    let glyph = &mut bank.glyphs[state.selected_idx];

    ui.horizontal(|ui| {
        ui.label("Naam:");
        if ui.text_edit_singleline(&mut glyph.label).changed() {
            events.changed = true;
        }
    });

    ui.horizontal_wrapped(|ui| {
        if ui
            .checkbox(&mut glyph.is_7x9, "7×9 half-dot")
            .on_hover_text("In 7×9 modus zijn horizontaal aangrenzende dots niet toegestaan (handleiding p. 46).")
            .changed()
        {
            glyph.sanitize();
            events.changed = true;
        }
        if ui
            .checkbox(&mut glyph.descender_shift, "Staartletter (m0=0x00)")
            .on_hover_text("Gebruik pinnen 2–9 in plaats van 1–8 voor dalende tekens (zoals g, j, p).")
            .changed()
        {
            events.changed = true;
        }
    });

    ui.add_space(6.0);

    // Interactive pixel dot matrix grid
    let cols = glyph.active_width();
    let cell_size = 26.0_f32;
    let grid_w = cols as f32 * cell_size;
    let grid_h = 8.0 * cell_size;

    ui.vertical_centered(|ui| {
        let (rect, _resp) = ui.allocate_exact_size(egui::vec2(grid_w, grid_h), egui::Sense::hover());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(245, 241, 230));

        for row in 0..8 {
            for col in 0..cols {
                let cell_rect = egui::Rect::from_min_size(
                    rect.min + egui::vec2(col as f32 * cell_size, row as f32 * cell_size),
                    egui::vec2(cell_size, cell_size),
                );
                let cell_resp = ui.interact(
                    cell_rect,
                    ui.id().with(("glyph_dot", state.selected_idx, col, row)),
                    egui::Sense::click(),
                );

                let dot_on = glyph.get_dot(col, row);
                let adjacent_blocked = !dot_on && glyph.has_adjacent_conflict(col, row);

                if cell_resp.clicked() {
                    glyph.set_dot_enforced(col, row, !dot_on);
                    events.changed = true;
                }

                // Grid lines
                painter.rect_stroke(
                    cell_rect,
                    0.0,
                    egui::Stroke::new(0.5_f32, egui::Color32::from_rgb(200, 195, 180)),
                    egui::StrokeKind::Inside,
                );

                let center = cell_rect.center();
                if dot_on {
                    painter.circle_filled(
                        center,
                        cell_size * 0.36,
                        egui::Color32::from_rgb(26, 28, 52),
                    );
                } else if adjacent_blocked {
                    // Show subtle warning dot indicating clicking here will clear its neighbor
                    painter.circle_stroke(
                        center,
                        cell_size * 0.22,
                        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(205, 135, 90)),
                    );
                } else if cell_resp.hovered() {
                    painter.circle_filled(
                        center,
                        cell_size * 0.30,
                        egui::Color32::from_rgba_unmultiplied(26, 28, 52, 70),
                    );
                }
            }
        }
    });

    if glyph.is_7x9 {
        ui.weak("Tip: Oranje cirkels geven aan dat een aangrenzende half-dot actief is (wordt automatisch vrijgemaakt bij klikken).");
    }

    ui.add_space(6.0);

    // Quick tools
    ui.horizontal_wrapped(|ui| {
        if ui.button("Leegmaken").clicked() {
            glyph.columns = [0u8; 7];
            events.changed = true;
        }
        if ui.button("Spiegelen H").clicked() {
            let w = glyph.active_width();
            glyph.columns[..w].reverse();
            events.changed = true;
        }
        if ui
            .button("Invoegen als tekstblok")
            .on_hover_text("Voegt een nieuw tekstblok toe met 'Eigen tekens (ESC %)' ingeschakeld")
            .clicked()
        {
            events.insert_char_code = Some(glyph.code);
        }
        if ui.button("🗑 Verwijderen").clicked() {
            delete_selected = true;
        }
    });

    // Live hex preview of ESC & 0 payload
    let payload = glyph.to_payload();
    let hex_cols: String = payload
        .columns
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    ui.add_space(4.0);
    ui.monospace(format!(
        "m0={:02X} | data: {}",
        payload.m0, hex_cols
    ));

    if delete_selected {
        bank.glyphs.remove(state.selected_idx);
        state.selected_idx = state.selected_idx.saturating_sub(1);
        events.changed = true;
    }

    events
}
