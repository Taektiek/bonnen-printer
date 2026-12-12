use eframe::egui;

use crate::protocol::decoder::{DecodedOp, decode_stream, format_hex_dump};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InspectorTab {
    #[default]
    Commands,
    HexDump,
}

#[derive(Default)]
pub struct InspectorCache {
    revision: u64,
    ops: Vec<DecodedOp>,
    hex_dump: String,
}

/// Live Star SP300 command disassembler and hex dump inspector panel (cached per revision).
pub fn show_inspector_panel(
    ui: &mut egui::Ui,
    bytes: &[u8],
    revision: u64,
    tab: &mut InspectorTab,
    cache: &mut InspectorCache,
) -> bool {
    let mut request_export_raw = false;

    if cache.revision != revision {
        cache.ops = decode_stream(bytes);
        cache.hex_dump = format_hex_dump(bytes);
        cache.revision = revision;
    }

    ui.horizontal(|ui| {
        ui.heading("Inspector");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button("Exporteer .prn")
                .on_hover_text("Ruwe SP300-bytes opslaan als .prn/.bin bestand")
                .clicked()
            {
                request_export_raw = true;
            }
        });
    });

    ui.horizontal(|ui| {
        ui.selectable_value(tab, InspectorTab::Commands, "Commando's");
        ui.selectable_value(tab, InspectorTab::HexDump, "Hex-dump");
        ui.weak(format!("({} bytes)", bytes.len()));
    });

    ui.separator();

    match tab {
        InspectorTab::Commands => {
            egui::ScrollArea::vertical()
                .id_salt("inspector_cmds_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("decoded_ops_grid")
                        .striped(true)
                        .num_columns(3)
                        .spacing([8.0, 3.0])
                        .show(ui, |ui| {
                            ui.strong("Offset");
                            ui.strong("Code");
                            ui.strong("Omschrijving");
                            ui.end_row();

                            for op in &cache.ops {
                                ui.monospace(format!("{:04X}", op.offset));
                                ui.monospace(&op.mnemonic);
                                ui.label(&op.description_nl);
                                ui.end_row();
                            }
                        });
                });
        }
        InspectorTab::HexDump => {
            let mut dump_ref = cache.hex_dump.as_str();
            egui::ScrollArea::both()
                .id_salt("inspector_hex_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut dump_ref)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
        }
    }

    request_export_raw
}
