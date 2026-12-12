use eframe::egui;

use crate::document::compiler::{CompiledDocument, format_paper_length_nl};
use crate::simulator::canvas::PaperEventMarker;

/// Maximum height per GPU texture tile so we never exceed OpenGL's `GL_MAX_TEXTURE_SIZE`.
const MAX_TILE_HEIGHT: usize = 2048;

struct PreviewTile {
    texture: egui::TextureHandle,
    size: [usize; 2],
}

/// Cached tiled GPU textures for the authentic Star SP300 dot-matrix paper strip preview.
pub struct PreviewState {
    pub zoom: f32,
    pub show_warnings: bool,
    tiles: Vec<PreviewTile>,
    markers: Vec<PaperEventMarker>,
    truncated: bool,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            show_warnings: false,
            tiles: Vec::new(),
            markers: Vec::new(),
            truncated: false,
        }
    }
}

impl PreviewState {
    /// Upload a freshly rendered RGBA buffer from the background worker as vertical GPU tiles.
    pub fn apply_render(
        &mut self,
        ctx: &egui::Context,
        width: usize,
        height: usize,
        rgba: &[u8],
        markers: Vec<PaperEventMarker>,
        truncated: bool,
    ) {
        self.tiles.clear();
        self.markers = markers;
        self.truncated = truncated;

        if width == 0 || height == 0 {
            return;
        }

        let row_bytes = width * 4;
        let mut y = 0usize;
        let mut tile_idx = 0usize;

        while y < height {
            let tile_h = (height - y).min(MAX_TILE_HEIGHT);
            let start = y * row_bytes;
            let end = (y + tile_h) * row_bytes;
            if end <= rgba.len() {
                let color_img =
                    egui::ColorImage::from_rgba_unmultiplied([width, tile_h], &rgba[start..end]);
                let tex = ctx.load_texture(
                    format!("sp300_paper_tile_{tile_idx}"),
                    color_img,
                    egui::TextureOptions::NEAREST,
                );
                self.tiles.push(PreviewTile {
                    texture: tex,
                    size: [width, tile_h],
                });
            }
            y += tile_h;
            tile_idx += 1;
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, compiled: &CompiledDocument, is_updating: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Voorbeeld (Dot-Matrix)");
            if is_updating {
                ui.spinner();
                ui.weak("Bijwerken...");
            }
            ui.separator();
            ui.add(egui::Slider::new(&mut self.zoom, 0.5..=2.5).text("Zoom"));
            ui.label(
                egui::RichText::new(format!(
                    "Lengte: {} | {} bytes",
                    format_paper_length_nl(compiled.estimated_length_cm),
                    compiled.bytes.len()
                ))
                .weak(),
            );
        });

        if !compiled.warnings.is_empty() {
            ui.horizontal(|ui| {
                let label = if self.show_warnings {
                    format!("Meldingen ({}) — verbergen ▴", compiled.warnings.len())
                } else {
                    format!("Meldingen ({}) — tonen ▾", compiled.warnings.len())
                };
                if ui
                    .small_button(
                        egui::RichText::new(label)
                            .color(egui::Color32::from_rgb(255, 215, 110)),
                    )
                    .clicked()
                {
                    self.show_warnings = !self.show_warnings;
                }
            });

            if self.show_warnings {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(70, 52, 20))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("preview_warnings_scroll")
                            .max_height(110.0)
                            .show(ui, |ui| {
                                for w in &compiled.warnings {
                                    ui.label(
                                        egui::RichText::new(format!("• {w}"))
                                            .small()
                                            .color(egui::Color32::from_rgb(255, 230, 160)),
                                    );
                                }
                            });
                    });
            }
        }

        ui.separator();

        egui::ScrollArea::both()
            .id_salt("paper_preview_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    if !self.tiles.is_empty() {
                        egui::Frame::NONE
                            .shadow(egui::Shadow {
                                offset: [0, 3],
                                blur: 10,
                                spread: 0,
                                color: egui::Color32::from_black_alpha(90),
                            })
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                                for tile in &self.tiles {
                                    let size = egui::vec2(
                                        tile.size[0] as f32 * self.zoom,
                                        tile.size[1] as f32 * self.zoom,
                                    );
                                    ui.image(egui::load::SizedTexture::new(tile.texture.id(), size));
                                }
                            });

                        if self.truncated {
                            ui.add_space(6.0);
                            ui.colored_label(
                                egui::Color32::from_rgb(240, 190, 90),
                                "Voorbeeld ingekort wegens lengte — bij afdrukken wordt wel het volledige document verzonden.",
                            );
                        }
                    } else {
                        ui.add_space(40.0);
                        ui.spinner();
                        ui.weak("Voorbeeld wordt opgebouwd...");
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
