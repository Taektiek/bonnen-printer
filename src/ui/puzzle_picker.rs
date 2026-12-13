//! Shared visual puzzle picker: search bar + balanced category filter pills +
//! crisp, evenly spaced card grid (no wasted space, no clipped text).
//! Used both in the Puzzels workspace tab and as a clean modal picker from the block editor.

use std::collections::HashMap;

use eframe::egui;

use crate::puzzles::registry::{self, PuzzleKind};

/// Thumbnail textures, keyed by puzzle kind (owned by the app, reused every frame).
pub type ThumbCache = HashMap<PuzzleKind, egui::TextureHandle>;

/// Balanced UI filter groups for the puzzle catalog (avoids 1-card categories).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PuzzleFilterGroup {
    #[default]
    All,
    LogicNumbers,
    DrawGrid,
    WordsGames,
}

impl PuzzleFilterGroup {
    pub const ALL: [PuzzleFilterGroup; 4] = [
        Self::All,
        Self::LogicNumbers,
        Self::DrawGrid,
        Self::WordsGames,
    ];

    pub fn label_nl(self) -> &'static str {
        match self {
            Self::All => "Alle",
            Self::LogicNumbers => "Cijfers & Logica",
            Self::DrawGrid => "Tekenen & Raster",
            Self::WordsGames => "Woord & Spel",
        }
    }

    pub fn matches(self, kind: PuzzleKind) -> bool {
        match self {
            Self::All => true,
            Self::LogicNumbers => matches!(
                kind,
                PuzzleKind::Sudoku
                    | PuzzleKind::Suguru
                    | PuzzleKind::Hitori
                    | PuzzleKind::Shikaku
            ),
            Self::DrawGrid => matches!(kind, PuzzleKind::Nonogram | PuzzleKind::Nurikabe),
            Self::WordsGames => matches!(kind, PuzzleKind::WordSearch | PuzzleKind::Bingo),
        }
    }

    pub fn group_for(kind: PuzzleKind) -> Self {
        match kind {
            PuzzleKind::Sudoku
            | PuzzleKind::Suguru
            | PuzzleKind::Hitori
            | PuzzleKind::Shikaku => Self::LogicNumbers,
            PuzzleKind::Nonogram | PuzzleKind::Nurikabe => Self::DrawGrid,
            PuzzleKind::WordSearch | PuzzleKind::Bingo => Self::WordsGames,
        }
    }
}

/// Persistent filter state for a puzzle picker instance.
#[derive(Debug, Clone, Default)]
pub struct PuzzlePickerFilter {
    pub query: String,
    pub group: PuzzleFilterGroup,
}

/// Outcome of rendering the puzzle picker grid for one frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct PickerResult {
    /// True if the selected `PuzzleKind` changed.
    pub changed: bool,
    /// True if the user double-clicked a card (e.g. to confirm & close a modal).
    pub confirmed: bool,
}

const MIN_CARD_W: f32 = 164.0;
const MAX_CARD_W: f32 = 225.0;
const CARD_H: f32 = 198.0;
const THUMB_BOX_W: f32 = 112.0;
const THUMB_BOX_H: f32 = 90.0;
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

/// Render a paper-framed thumbnail of one puzzle, preserving aspect ratio cleanly.
pub fn puzzle_thumb_framed(
    ui: &mut egui::Ui,
    thumbs: &mut ThumbCache,
    kind: PuzzleKind,
    box_w: f32,
    box_h: f32,
) {
    let tex = ensure_thumb(&ui.ctx().clone(), thumbs, kind);
    let ts = tex.size_vec2();
    let inner_w = (box_w - 10.0).max(16.0);
    let inner_h = (box_h - 10.0).max(16.0);
    let scale = (inner_w / ts.x).min(inner_h / ts.y);
    let draw_size = egui::vec2(ts.x * scale, ts.y * scale);

    let (rect, _) = ui.allocate_exact_size(egui::vec2(box_w, box_h), egui::Sense::hover());
    ui.painter().rect(
        rect,
        6.0,
        egui::Color32::from_rgb(249, 246, 238),
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 45)),
        egui::StrokeKind::Inside,
    );
    let img_rect = egui::Rect::from_center_size(rect.center(), draw_size);
    ui.painter().image(
        tex.id(),
        img_rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// Render search box (with clear button) + category filter pills.
pub fn show_picker_filters(ui: &mut egui::Ui, filter: &mut PuzzlePickerFilter) {
    // Search bar with clear button
    ui.horizontal(|ui| {
        let clear_w = if filter.query.is_empty() { 0.0 } else { 32.0 };
        let edit_w = (ui.available_width() - clear_w).max(100.0);
        ui.add(
            egui::TextEdit::singleline(&mut filter.query)
                .hint_text("Zoek op naam of omschrijving…")
                .desired_width(edit_w),
        );
        if !filter.query.is_empty()
            && ui
                .button("×")
                .on_hover_text("Zoekopdracht wissen")
                .clicked()
        {
            filter.query.clear();
        }
    });

    ui.add_space(4.0);

    // Balanced category filter chips with counts
    ui.horizontal_wrapped(|ui| {
        for group in PuzzleFilterGroup::ALL {
            let count = PuzzleKind::ALL
                .iter()
                .filter(|&&k| group.matches(k))
                .count();
            let label = format!("{} ({count})", group.label_nl());
            if ui
                .selectable_label(filter.group == group, label)
                .clicked()
            {
                filter.group = group;
            }
        }
    });
}

fn matches_filter(kind: PuzzleKind, filter: &PuzzlePickerFilter) -> bool {
    if !filter.group.matches(kind) {
        return false;
    }
    let q = filter.query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    kind.label().to_lowercase().contains(&q)
        || kind.blurb().to_lowercase().contains(&q)
        || kind.category().to_lowercase().contains(&q)
        || PuzzleFilterGroup::group_for(kind)
            .label_nl()
            .to_lowercase()
            .contains(&q)
}

/// One clickable puzzle card with fixed geometry and non-overflowing text.
fn puzzle_card(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    thumbs: &mut ThumbCache,
    kind: PuzzleKind,
    is_selected: bool,
    card_w: f32,
) -> (bool, bool) {
    let tex = ensure_thumb(ctx, thumbs, kind);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(card_w, CARD_H), egui::Sense::click());

    let visuals = ui.visuals().clone();
    let (bg, stroke) = if is_selected {
        (
            visuals.selection.bg_fill.gamma_multiply(0.32),
            egui::Stroke::new(2.0_f32, visuals.selection.bg_fill),
        )
    } else if response.hovered() {
        (
            visuals.widgets.hovered.bg_fill,
            egui::Stroke::new(1.2_f32, visuals.widgets.hovered.fg_stroke.color),
        )
    } else {
        (
            visuals.faint_bg_color,
            egui::Stroke::new(1.0_f32, visuals.widgets.noninteractive.bg_stroke.color),
        )
    };
    ui.painter()
        .rect(rect, 10.0, bg, stroke, egui::StrokeKind::Inside);

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // Selected indicator dot in top-right corner
    if is_selected {
        let badge_center = egui::pos2(rect.right() - 14.0, rect.top() + 14.0);
        ui.painter()
            .circle_filled(badge_center, 5.0, visuals.selection.bg_fill);
    }

    let inner = rect.shrink(10.0);
    let thumb_w = (inner.width()).min(THUMB_BOX_W);
    let thumb_h = THUMB_BOX_H;

    let ts = tex.size_vec2();
    let tscale = ((thumb_w - 10.0) / ts.x).min((thumb_h - 10.0) / ts.y);
    let draw_size = egui::vec2(ts.x * tscale, ts.y * tscale);

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    child.set_width(inner.width());
    child.vertical_centered(|ui| {
        // Paper-framed thumbnail
        let (trect, _) =
            ui.allocate_exact_size(egui::vec2(thumb_w, thumb_h), egui::Sense::hover());
        ui.painter().rect(
            trect,
            6.0,
            egui::Color32::from_rgb(249, 246, 238),
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 45)),
            egui::StrokeKind::Inside,
        );
        let img_rect = egui::Rect::from_center_size(trect.center(), draw_size);
        ui.painter().image(
            tex.id(),
            img_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );

        ui.add_space(6.0);
        ui.label(egui::RichText::new(kind.label()).strong());
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(kind.blurb())
                    .small()
                    .color(ui.visuals().weak_text_color()),
            )
            .wrap(),
        );
    });

    (response.clicked(), response.double_clicked())
}

/// Render a clean, uniform, tightly spaced responsive grid of puzzle cards.
/// Every visible puzzle fits comfortably without 1-item category fragmentation.
pub fn show_puzzle_grid(
    ui: &mut egui::Ui,
    thumbs: &mut ThumbCache,
    selected: &mut PuzzleKind,
    filter: &PuzzlePickerFilter,
) -> PickerResult {
    let mut res = PickerResult::default();
    let ctx = ui.ctx().clone();

    let visible: Vec<PuzzleKind> = PuzzleKind::ALL
        .iter()
        .copied()
        .filter(|&k| matches_filter(k, filter))
        .collect();

    if visible.is_empty() {
        ui.add_space(16.0);
        ui.vertical_centered(|ui| {
            ui.weak(format!("Geen puzzels gevonden voor \"{}\".", filter.query.trim()));
        });
        return res;
    }

    let avail_w = ui.available_width().max(MIN_CARD_W);
    let cols = (((avail_w + GAP) / (MIN_CARD_W + GAP)).floor() as usize).max(1);
    let card_w = (((avail_w - GAP * (cols.saturating_sub(1)) as f32) / cols as f32)
        .clamp(MIN_CARD_W, MAX_CARD_W))
    .floor();

    for row in visible.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for &kind in row {
                let (clicked, dbl) =
                    puzzle_card(ui, &ctx, thumbs, kind, *selected == kind, card_w);
                if clicked || dbl {
                    if *selected != kind {
                        *selected = kind;
                        res.changed = true;
                    }
                    if dbl {
                        res.confirmed = true;
                    }
                }
            }
        });
        ui.add_space(GAP);
    }

    res
}

/// Clean modal dialog for choosing a puzzle kind from the block editor without
/// cramming a nested scrollable gallery into the narrow block detail pane.
pub fn show_puzzle_picker_modal(
    ctx: &egui::Context,
    open: &mut bool,
    thumbs: &mut ThumbCache,
    selected: &mut PuzzleKind,
    filter: &mut PuzzlePickerFilter,
) -> bool {
    if !*open {
        return false;
    }
    let mut changed = false;
    let mut close_now = false;
    let mut keep_open = true;

    egui::Window::new("Puzzel kiezen")
        .open(&mut keep_open)
        .resizable(true)
        .collapsible(false)
        .default_size(egui::vec2(740.0, 540.0))
        .min_size(egui::vec2(420.0, 360.0))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            egui::TopBottomPanel::top("puzzle_modal_top")
                .frame(egui::Frame::NONE)
                .show_inside(ui, |ui| {
                    show_picker_filters(ui, filter);
                    ui.add_space(6.0);
                });

            egui::TopBottomPanel::bottom("puzzle_modal_bottom")
                .frame(egui::Frame::NONE)
                .show_inside(ui, |ui| {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.weak(format!("Geselecteerd: {}", selected.label()));
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .button(egui::RichText::new("Bevestigen").strong())
                                    .clicked()
                                {
                                    close_now = true;
                                }
                            },
                        );
                    });
                });

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show_inside(ui, |ui| {
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .id_salt("puzzle_modal_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let r = show_puzzle_grid(ui, thumbs, selected, filter);
                            if r.changed {
                                changed = true;
                            }
                            if r.confirmed {
                                close_now = true;
                            }
                        });
                });
        });

    if !keep_open || close_now {
        *open = false;
    }

    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_puzzle_picker_modal_does_not_grow_vertically() {
        let ctx = egui::Context::default();
        let mut open = true;
        let mut thumbs = ThumbCache::new();
        let mut selected = PuzzleKind::Sudoku;
        let mut filter = PuzzlePickerFilter::default();

        let mut heights = Vec::new();
        for _ in 0..20 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(1280.0, 900.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                show_puzzle_picker_modal(ctx, &mut open, &mut thumbs, &mut selected, &mut filter);
            });
            if let Some(rect) = ctx.memory(|m| m.area_rect(egui::Id::new("Puzzel kiezen"))) {
                heights.push(rect.height());
            }
        }

        assert!(heights.len() >= 10, "expected modal area rect to be recorded");
        let h_early = heights[3];
        let h_late = *heights.last().unwrap();
        assert!(
            (h_late - h_early).abs() < 1.0,
            "modal height drifted from {h_early} to {h_late}: {heights:?}"
        );
    }
}
