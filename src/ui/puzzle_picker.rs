//! Shared visual puzzle picker: a grid of preview thumbnails with labels and
//! one-line descriptions, used both in the block editor and the Puzzels tab.

use std::collections::HashMap;

use eframe::egui;

use crate::puzzles::registry::{self, PuzzleKind};

/// Thumbnail textures, keyed by puzzle kind (owned by the app, reused every frame).
pub type ThumbCache = HashMap<PuzzleKind, egui::TextureHandle>;

/// Decode the cached preview PNG for `kind` and upload it as an egui texture once.
fn ensure_thumb(
    ctx: &egui::Context,
    thumbs: &mut ThumbCache,
    kind: PuzzleKind,
) -> egui::TextureHandle {
    if let Some(tex) = thumbs.get(&kind) {
        return tex.clone();
    }
    let png = registry::preview_png(kind);
    let decoded = image::load_from_memory(&png)
        .map(|img| img.to_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 0, 0, 255])));
    let size = [decoded.width() as usize, decoded.height() as usize];
    let flat: Vec<u8> = decoded.as_raw().clone();
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, &flat);
    let tex = ctx.load_texture(
        format!("puzzle_thumb_{kind:?}"),
        color_img,
        egui::TextureOptions::LINEAR,
    );
    thumbs.insert(kind, tex.clone());
    tex
}

/// Render the visual picker grid. Returns true when the selection changed.
/// `cols` controls how many thumbnails per row.
pub fn puzzle_picker_grid(
    ui: &mut egui::Ui,
    thumbs: &mut ThumbCache,
    selected: &mut PuzzleKind,
    cols: usize,
) -> bool {
    let mut changed = false;
    let ctx = ui.ctx().clone();

    // Group by category, preserving registry order
    let mut categories: Vec<&'static str> = Vec::new();
    for kind in PuzzleKind::ALL {
        let cat = kind.category();
        if !categories.contains(&cat) {
            categories.push(cat);
        }
    }

    for cat in categories {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(cat).strong().small());
        egui::Grid::new(("puzzle_picker", cat))
            .num_columns(cols)
            .min_col_width(112.0)
            .max_col_width(112.0)
            .spacing(egui::vec2(8.0, 8.0))
            .show(ui, |ui| {
                let mut count = 0;
                for kind in PuzzleKind::ALL {
                    if kind.category() != cat {
                        continue;
                    }
                    let tex = ensure_thumb(&ctx, thumbs, *kind);
                    let is_sel = *selected == *kind;
                    let frame = if is_sel {
                        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(
                            2.0_f32,
                            ui.visuals().selection.bg_fill,
                        ))
                    } else {
                        egui::Frame::group(ui.style())
                    };
                    // Fixed-size cell so long blurbs can never stretch the panel
                    let cell = ui.allocate_ui(egui::vec2(112.0, 132.0), |ui| {
                        frame.show(ui, |ui| {
                            ui.set_width(104.0);
                            ui.vertical_centered(|ui| {
                                let img = egui::Image::new(egui::load::SizedTexture::new(
                                    tex.id(),
                                    egui::vec2(80.0, 80.0),
                                ));
                                if ui
                                    .add(egui::Button::image_and_text(
                                        img,
                                        egui::RichText::new(kind.label()).small(),
                                    ))
                                    .clicked()
                                {
                                    changed = true;
                                }
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(kind.blurb())
                                            .small()
                                            .color(ui.visuals().weak_text_color()),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                    });
                    let _ = cell;
                    count += 1;
                    if count % cols == 0 {
                        ui.end_row();
                    }
                }
            });
    }
    if changed {
        *selected = *selected; // keep borrow happy; caller resets dependent fields
    }
    changed
}
