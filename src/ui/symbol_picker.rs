use eframe::egui;

use crate::protocol::codepage::{CodePage, picker_symbols};
use crate::protocol::custom_chars::CustomGlyphBank;

/// Modal window allowing the user to pick special SP300 symbols or custom characters
/// and insert them into a target `TextBlock`.
pub fn show_symbol_picker_window(
    ctx: &egui::Context,
    open_for_block: &mut Option<usize>,
    codepage: CodePage,
    custom_bank: &CustomGlyphBank,
) -> Option<(usize, char)> {
    let target_block = (*open_for_block)?;
    let mut picked: Option<(usize, char)> = None;
    let mut keep_open = true;

    egui::Window::new("Speciale tekens & symbolen")
        .open(&mut keep_open)
        .resizable(true)
        .default_width(380.0)
        .show(ctx, |ui| {
            ui.label(format!("Actieve tekentabel: {}", codepage.label_nl()));
            ui.separator();

            let symbols = picker_symbols(codepage);
            ui.horizontal_wrapped(|ui| {
                for sym in symbols {
                    let btn = egui::Button::new(
                        egui::RichText::new(sym.display.to_string())
                            .size(18.0)
                            .monospace(),
                    )
                    .min_size(egui::vec2(34.0, 32.0));

                    if ui
                        .add(btn)
                        .on_hover_text(format!("{} (0x{:02X})", sym.label, sym.code))
                        .clicked()
                    {
                        picked = Some((target_block, sym.display));
                    }
                }
            });

            if !custom_bank.glyphs.is_empty() {
                ui.separator();
                ui.label(egui::RichText::new("Eigen downloadbare tekens (zet 'Eigen tekens' aan op het blok):").strong());
                ui.horizontal_wrapped(|ui| {
                    for g in &custom_bank.glyphs {
                        let ch = g.code as char;
                        if ui
                            .button(format!("'{}' — {}", ch, g.label))
                            .on_hover_text(format!("ASCII 0x{:02X}", g.code))
                            .clicked()
                        {
                            picked = Some((target_block, ch));
                        }
                    }
                });
            }
        });

    if !keep_open {
        *open_for_block = None;
    }

    picked
}
