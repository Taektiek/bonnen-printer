use eframe::egui;

use crate::document::compiler::CompiledDocument;
use crate::document::profile::PrinterProfile;
use crate::simulator::canvas::{PaperEventMarker, simulate_commands};

/// Cached GPU texture for the authentic Star SP300 dot-matrix paper strip preview.
pub struct PreviewState {
    pub zoom: f32,
    texture: Option<egui::TextureHandle>,
    img_size: [usize; 2],
    markers: Vec<PaperEventMarker>,
    dirty: bool,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            texture: None,
            img_size: [0, 0],
            markers: Vec::new(),
            dirty: true,
        }
    }
}

impl PreviewState {
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn ensure_updated(
        &mut self,
        ctx: &egui::Context,
        compiled: &CompiledDocument,
        profile: &PrinterProfile,
    ) {
        if !self.dirty && self.texture.is_some() {
            return;
        }
        let paper = simulate_commands(&compiled.commands, profile);
        self.markers = paper.markers.clone();
        let (w, h, rgba) = paper.render_rgba();
        let color_img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
        self.img_size = [w, h];
        self.texture = Some(ctx.load_texture(
            "sp300_paper_preview",
            color_img,
            egui::TextureOptions::NEAREST,
        ));
        self.dirty = false;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, compiled: &CompiledDocument) {
        ui.horizontal(|ui| {
            ui.heading("Voorbeeld (Dot-Matrix)");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Slider::new(&mut self.zoom, 0.5..=2.5).text("Zoom"));
                ui.label(
                    egui::RichText::new(format!("{} bytes", compiled.bytes.len())).weak(),
                );
            });
        });

        if !compiled.warnings.is_empty() {
            egui::Frame::group(ui.style())
                .fill(egui::Color32::from_rgb(70, 52, 20))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "⚠ {} melding(en) bij compileren:",
                            compiled.warnings.len()
                        ))
                        .strong()
                        .color(egui::Color32::from_rgb(255, 215, 110)),
                    );
                    for w in compiled.warnings.iter().take(4) {
                        ui.label(
                            egui::RichText::new(format!("• {w}"))
                                .small()
                                .color(egui::Color32::from_rgb(255, 230, 160)),
                        );
                    }
                    if compiled.warnings.len() > 4 {
                        ui.weak(format!("... en {} meer", compiled.warnings.len() - 4));
                    }
                });
        }

        ui.separator();

        egui::ScrollArea::both()
            .id_salt("paper_preview_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    if let Some(tex) = &self.texture {
                        let size = egui::vec2(
                            self.img_size[0] as f32 * self.zoom,
                            self.img_size[1] as f32 * self.zoom,
                        );
                        egui::Frame::NONE
                            .shadow(egui::Shadow {
                                offset: [0, 3],
                                blur: 10,
                                spread: 0,
                                color: egui::Color32::from_black_alpha(90),
                            })
                            .show(ui, |ui| {
                                ui.image(egui::load::SizedTexture::new(tex.id(), size));
                            });
                    }

                    if !self.markers.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.weak("Hardware-gebeurtenissen op bon:");
                            for m in &self.markers {
                                ui.label(
                                    egui::RichText::new(format!("[{}]", m.label_nl))
                                        .small()
                                        .color(egui::Color32::from_rgb(220, 140, 100)),
                                );
                            }
                        });
                    }
                });
            });
    }
}
