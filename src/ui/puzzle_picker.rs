//! Shared visual puzzle picker: a responsive grid of clickable "cards", each with
//! a preview thumbnail, label and one-line blurb. Used in the block editor and
//! the Puzzels tab.

use std::collections::HashMap;

use eframe::egui;

use crate::puzzles::registry::{self, PuzzleKind};

/// Thumbnail textures, keyed by puzzle kind (owned by the app, reused every frame).
pub type ThumbCache = HashMap<PuzzleKind, egui::TextureHandle>;

const CARD_W: f32 = 150.0;
const CARD_H: f32 = 172.0;
const THUMB: f32 = 84.0;
const GAP: f32 = 10.0;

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

/// One clickable puzzle card. Returns true when clicked.
fn puzzle_card(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    thumbs: &mut ThumbCache,
    kind: PuzzleKind,
    is_selected: bool,
) -> bool {
    let tex = ensure_thumb(ctx, thumbs, kind);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(CARD_W, CARD_H),
        egui::Sense::click(),
    );

    // Card background: selection fill, hover fill, or subtle inactive fill
    let visuals = ui.visuals().clone();
    let (bg, stroke) = if is_selected {
        (
            visuals.selection.bg_fill.gamma_multiply(0.35),
            egui::Stroke::new(2.0_f32, visuals.selection.stroke.color),
        )
    } else if response.hovered() {
        (
            visuals.widgets.hovered.bg_fill,
            egui::Stroke::new(1.0_f32, visuals.widgets.hovered.fg_stroke.color),
        )
    } else {
        (
            visuals.widgets.inactive.bg_fill.gamma_multiply(0.6),
            egui::Stroke::new(1.0_f32, visuals.widgets.inactive.bg_stroke.color),
        )
    };
    ui.painter().rect(rect, 10.0, bg, stroke, egui::StrokeKind::Inside);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // Content: thumbnail, label, blurb — all centered, inside the card
    let inner = rect.shrink(10.0);
    // Fit the thumbnail into the square box, preserving aspect ratio (tall
    // puzzles like Suguru would otherwise be squished).
    let ts = tex.size_vec2();
    let tscale = (THUMB / ts.x).min(THUMB / ts.y);
    let thumb_size = egui::vec2(ts.x * tscale, ts.y * tscale);
    ui.allocate_new_ui(
        egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Center)),
        |ui| {
            ui.set_width(inner.width());
            ui.vertical_centered(|ui| {
                ui.add_space(2.0);
                ui.add(
                    egui::Image::new(egui::load::SizedTexture::new(tex.id(), thumb_size))
                        .corner_radius(6.0),
                );
                ui.add_space(6.0);
                ui.label(egui::RichText::new(kind.label()).strong().small());
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(kind.blurb())
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    )
                    .wrap(),
                );
            });
        },
    );

    response.clicked()
}

/// Render just the preview thumbnail of one puzzle (used for the "selected"
/// preview outside the picker grid).
pub fn puzzle_thumb(
    ui: &mut egui::Ui,
    thumbs: &mut ThumbCache,
    kind: PuzzleKind,
    size: f32,
) {
    let tex = ensure_thumb(&ui.ctx().clone(), thumbs, kind);
    // Preserve aspect ratio inside the square `size` box.
    let ts = tex.size_vec2();
    let scale = (size / ts.x).min(size / ts.y);
    ui.add(
        egui::Image::new(egui::load::SizedTexture::new(
            tex.id(),
            egui::vec2(ts.x * scale, ts.y * scale),
        ))
        .corner_radius(6.0),
    );
}

/// Case-insensitive live filter: matches against label, blurb and category.
fn matches_query(kind: PuzzleKind, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    kind.label().to_lowercase().contains(q)
        || kind.blurb().to_lowercase().contains(q)
        || kind.category().to_lowercase().contains(q)
}

/// Render the visual picker grid, grouped by category. Returns true when the
/// selection changed. `max_cols` caps the column count; the actual count is
/// derived from the available width so cards never overflow the panel.
/// `query` filters the visible cards live (empty = show all).
pub fn puzzle_picker_grid(
    ui: &mut egui::Ui,
    thumbs: &mut ThumbCache,
    selected: &mut PuzzleKind,
    max_cols: usize,
    query: &str,
) -> bool {
    let mut changed = false;
    let ctx = ui.ctx().clone();
    let q = query.trim().to_lowercase();

    let cols = (((ui.available_width() / (CARD_W + GAP)).floor() as usize)
        .max(1))
        .min(max_cols.max(1));

    // Group by category, preserving registry order
    let mut categories: Vec<&'static str> = Vec::new();
    for kind in PuzzleKind::ALL {
        let cat = kind.category();
        if !categories.contains(&cat) {
            categories.push(cat);
        }
    }

    let visible: Vec<PuzzleKind> = PuzzleKind::ALL
        .iter()
        .copied()
        .filter(|k| matches_query(*k, &q))
        .collect();

    if !q.is_empty() {
        ui.weak(format!(
            "{} van {} puzzels",
            visible.len(),
            PuzzleKind::ALL.len()
        ));
        ui.add_space(2.0);
    }
    if visible.is_empty() {
        ui.weak(format!("Geen puzzels gevonden voor \"{query}\""));
        return changed;
    }

    for cat in categories {
        if !visible.iter().any(|k| k.category() == cat) {
            continue;
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(cat.to_uppercase())
                .small()
                .strong()
                .color(ui.visuals().weak_text_color()),
        );
        ui.add_space(4.0);
        egui::Grid::new(("puzzle_picker", cat))
            .num_columns(cols)
            .min_col_width(CARD_W)
            .max_col_width(CARD_W)
            .spacing(egui::vec2(GAP, GAP))
            .show(ui, |ui| {
                let mut count = 0;
                for kind in &visible {
                    if kind.category() != cat {
                        continue;
                    }
                    if puzzle_card(ui, &ctx, thumbs, *kind, *selected == *kind) {
                        *selected = *kind;
                        changed = true;
                    }
                    count += 1;
                    if count % cols == 0 {
                        ui.end_row();
                    }
                }
            });
    }
    changed
}

/// A single-line search box whose text is persisted in egui's temp memory under
/// `id`, so callers don't need to own the state. Returns the current query.
pub fn puzzle_search_box(ui: &mut egui::Ui, id_salt: &str) -> String {
    let id = ui.id().with(id_salt);
    let mut query = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_default();
    ui.add(
        egui::TextEdit::singleline(&mut query)
            .hint_text("Zoek puzzel…")
            .desired_width(ui.available_width()),
    );
    ui.data_mut(|d| d.insert_temp(id, query.clone()));
    query
}
