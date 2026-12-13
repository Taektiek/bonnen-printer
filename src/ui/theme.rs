use eframe::egui;

/// User-configurable accessibility & visual presentation preferences.
#[derive(Debug, Clone, PartialEq)]
pub struct UiPreferences {
    pub dark_mode: bool,
    pub high_contrast: bool,
    /// Font & spacing multiplier (1.0 = normal, 1.15 = large, 1.30 = extra large).
    pub ui_scale: f32,
    pub show_tools_panel: bool,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            dark_mode: true,
            high_contrast: false,
            ui_scale: 1.05,
            show_tools_panel: true,
        }
    }
}

/// Apply an accessible, well-spaced egui theme with readable typography and clear focus rings.
pub fn apply_accessible_style(ctx: &egui::Context, prefs: &UiPreferences) {
    let mut visuals = if prefs.dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    if prefs.dark_mode {
        if prefs.high_contrast {
            visuals.panel_fill = egui::Color32::from_rgb(12, 13, 16);
            visuals.window_fill = egui::Color32::from_rgb(18, 20, 24);
            visuals.faint_bg_color = egui::Color32::from_rgb(26, 29, 36);
            visuals.override_text_color = Some(egui::Color32::from_rgb(248, 250, 252));
            visuals.selection.bg_fill = egui::Color32::from_rgb(38, 125, 220);
            visuals.selection.stroke = egui::Stroke::new(2.0_f32, egui::Color32::WHITE);
        } else {
            visuals.panel_fill = egui::Color32::from_rgb(24, 26, 31);
            visuals.window_fill = egui::Color32::from_rgb(30, 33, 39);
            visuals.faint_bg_color = egui::Color32::from_rgb(34, 38, 46);
            visuals.selection.bg_fill = egui::Color32::from_rgb(42, 114, 196);
        }
    } else if prefs.high_contrast {
        visuals.panel_fill = egui::Color32::WHITE;
        visuals.window_fill = egui::Color32::WHITE;
        visuals.faint_bg_color = egui::Color32::from_rgb(238, 241, 246);
        visuals.override_text_color = Some(egui::Color32::BLACK);
        visuals.selection.bg_fill = egui::Color32::from_rgb(0, 82, 180);
        visuals.selection.stroke = egui::Stroke::new(2.0_f32, egui::Color32::BLACK);
    } else {
        visuals.panel_fill = egui::Color32::from_rgb(244, 246, 249);
        visuals.window_fill = egui::Color32::from_rgb(252, 253, 255);
        visuals.faint_bg_color = egui::Color32::from_rgb(234, 238, 244);
        visuals.selection.bg_fill = egui::Color32::from_rgb(34, 106, 188);
    }

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;

    let s = prefs.ui_scale.clamp(0.9, 1.4);
    style.spacing.item_spacing = egui::vec2((8.0 * s).round(), (7.0 * s).round());
    style.spacing.button_padding = egui::vec2((10.0 * s).round(), (5.5 * s).round());
    style.spacing.interact_size = egui::vec2((40.0 * s).round(), (26.0 * s).round());
    style.spacing.indent = (16.0 * s).round();

    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::proportional(19.0 * s),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::proportional(14.0 * s),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::proportional(14.0 * s),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::proportional(12.0 * s),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::monospace(13.5 * s),
    );

    ctx.set_style(style);
}
