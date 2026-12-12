use eframe::egui;

use crate::document::profile::PrinterProfile;
use crate::protocol::commands::Sp300Command;
use crate::protocol::status::PrinterStatus;
use crate::transport::PrinterTransport;
use crate::transport::mock::MockTransport;
use crate::transport::serial::{
    DataBits, FlowControl, Parity, SUPPORTED_BAUD_RATES, SerialConfig, SerialTransport, StopBits,
    list_serial_ports,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionMode {
    VirtualMock,
    SerialRs232,
}

pub struct PrinterPanelState {
    pub mode: ConnectionMode,
    pub serial_config: SerialConfig,
    pub available_ports: Vec<String>,
    pub serial_transport: Option<SerialTransport>,
    pub mock_transport: MockTransport,
    pub last_status: PrinterStatus,
    pub feed_n_lines: u8,
    pub last_feedback: String,
}

impl Default for PrinterPanelState {
    fn default() -> Self {
        let ports = list_serial_ports();
        let mut serial_config = SerialConfig::default();
        if let Some(first) = ports.first() {
            serial_config.port = first.clone();
        }
        Self {
            mode: ConnectionMode::VirtualMock,
            serial_config,
            available_ports: ports,
            serial_transport: None,
            mock_transport: MockTransport::default(),
            last_status: PrinterStatus::default(),
            feed_n_lines: 3,
            last_feedback: "Virtuele SP300 actief (testmodus).".into(),
        }
    }
}

impl PrinterPanelState {
    pub fn send_bytes(&mut self, bytes: &[u8]) -> Result<String, String> {
        match self.mode {
            ConnectionMode::VirtualMock => {
                self.mock_transport
                    .send(bytes)
                    .map_err(|e| e.to_string())?;
                self.last_status = self.mock_transport.simulated_status;
                let msg = format!(
                    "Verzonden ({} bytes) naar {}.",
                    bytes.len(),
                    self.mock_transport.name()
                );
                self.last_feedback = msg.clone();
                Ok(msg)
            }
            ConnectionMode::SerialRs232 => {
                if let Some(ser) = &mut self.serial_transport {
                    ser.send(bytes).map_err(|e| e.to_string())?;
                    let msg = format!("Verzonden ({} bytes) naar {}.", bytes.len(), ser.name());
                    self.last_feedback = msg.clone();
                    Ok(msg)
                } else {
                    Err("Niet verbonden met seriële poort. Klik eerst op 'Verbinden'.".into())
                }
            }
        }
    }

    pub fn poll_status(&mut self) {
        let res = match self.mode {
            ConnectionMode::VirtualMock => self.mock_transport.query_status(),
            ConnectionMode::SerialRs232 => match &mut self.serial_transport {
                Some(ser) => ser.query_status(),
                None => {
                    self.last_feedback = "Geen seriële verbinding actief.".into();
                    return;
                }
            },
        };
        match res {
            Ok(st) => {
                self.last_status = st;
                self.last_feedback = format!("Status: {} (0x{:02X})", st.summary_nl(), st.raw);
            }
            Err(e) => {
                self.last_feedback = format!("Status opvragen mislukt: {e}");
            }
        }
    }

    pub fn send_single_command(&mut self, cmd: Sp300Command, label_nl: &str) {
        let bytes = cmd.to_bytes();
        match self.send_bytes(&bytes) {
            Ok(_) => self.last_feedback = format!("Uitgevoerd: {label_nl}"),
            Err(e) => self.last_feedback = format!("Fout bij {label_nl}: {e}"),
        }
    }
}

pub fn show_printer_panel(
    ui: &mut egui::Ui,
    state: &mut PrinterPanelState,
    profile: &PrinterProfile,
) {
    ui.heading("Printer & Verbinding");

    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut state.mode,
            ConnectionMode::VirtualMock,
            "Virtueel (Test)",
        );
        ui.selectable_value(
            &mut state.mode,
            ConnectionMode::SerialRs232,
            "Serieel (RS-232C)",
        );
    });

    ui.add_space(4.0);

    match state.mode {
        ConnectionMode::VirtualMock => {
            ui.label(
                egui::RichText::new("● Virtuele SP300 actief (geen hardware nodig)")
                    .color(egui::Color32::from_rgb(100, 210, 120)),
            );
            ui.weak(format!(
                "Opdrachten: {} | Totaal verzonden: {} bytes",
                state.mock_transport.job_count, state.mock_transport.total_bytes_sent
            ));

            ui.add_space(4.0);
            ui.collapsing("Simuleer printerstatus (<ENQ>)", |ui| {
                let st = &mut state.mock_transport.simulated_status;
                if ui.checkbox(&mut st.paper_empty, "Papier op").changed()
                    || ui
                        .checkbox(&mut st.mechanical_error, "Mechanische fout / klep open")
                        .changed()
                    || ui.checkbox(&mut st.buffer_empty, "Buffer leeg").changed()
                    || ui
                        .checkbox(&mut st.buffer_overflow, "Buffer overloop")
                        .changed()
                    || ui.checkbox(&mut st.framing_error, "Framing-fout").changed()
                {
                    st.raw = st.to_byte();
                    state.last_status = *st;
                }
            });
        }

        ConnectionMode::SerialRs232 => {
            let connected = state.serial_transport.is_some();
            ui.horizontal(|ui| {
                ui.label("Poort:");
                ui.add_enabled(
                    !connected,
                    egui::TextEdit::singleline(&mut state.serial_config.port).desired_width(130.0),
                );
                if ui
                    .small_button("Zoeken")
                    .on_hover_text("Seriële poorten zoeken")
                    .clicked()
                {
                    state.available_ports = list_serial_ports();
                    if let Some(first) = state.available_ports.first() {
                        if !connected {
                            state.serial_config.port = first.clone();
                        }
                    }
                }
            });

            if !state.available_ports.is_empty() && !connected {
                ui.horizontal_wrapped(|ui| {
                    ui.weak("Gevonden:");
                    for p in &state.available_ports {
                        if ui.small_button(p).clicked() {
                            state.serial_config.port = p.clone();
                        }
                    }
                });
            }

            ui.add_enabled_ui(!connected, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Baudrate:");
                    egui::ComboBox::from_id_salt("baud_combo")
                        .selected_text(format!("{} bps", state.serial_config.baud_rate))
                        .show_ui(ui, |ui| {
                            for b in SUPPORTED_BAUD_RATES {
                                ui.selectable_value(
                                    &mut state.serial_config.baud_rate,
                                    b,
                                    format!("{b} bps"),
                                );
                            }
                        });
                });

                ui.horizontal(|ui| {
                    ui.label("Databits:");
                    ui.selectable_value(&mut state.serial_config.data_bits, DataBits::Seven, "7");
                    ui.selectable_value(&mut state.serial_config.data_bits, DataBits::Eight, "8");
                    ui.label("Stop:");
                    ui.selectable_value(&mut state.serial_config.stop_bits, StopBits::One, "1");
                    ui.selectable_value(&mut state.serial_config.stop_bits, StopBits::Two, "2");
                });

                ui.horizontal(|ui| {
                    ui.label("Pariteit:");
                    for p in [Parity::None, Parity::Odd, Parity::Even] {
                        ui.selectable_value(&mut state.serial_config.parity, p, p.label_nl());
                    }
                });

                ui.horizontal(|ui| {
                    ui.label("Flow:");
                    egui::ComboBox::from_id_salt("flow_combo")
                        .selected_text(state.serial_config.flow_control.label_nl())
                        .width(185.0)
                        .show_ui(ui, |ui| {
                            for fc in FlowControl::ALL {
                                ui.selectable_value(
                                    &mut state.serial_config.flow_control,
                                    fc,
                                    fc.label_nl(),
                                );
                            }
                        });
                });
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if !connected {
                    if ui.button("Verbinden").clicked() {
                        match SerialTransport::open(state.serial_config.clone()) {
                            Ok(ser) => {
                                state.last_feedback = format!("Verbonden met {}", ser.name());
                                state.serial_transport = Some(ser);
                            }
                            Err(e) => {
                                state.last_feedback = e.to_string();
                            }
                        }
                    }
                } else {
                    if ui.button("Verbreken").clicked() {
                        state.serial_transport = None;
                        state.last_feedback = "Seriële verbinding verbroken.".into();
                    }
                    ui.colored_label(egui::Color32::from_rgb(100, 210, 120), "● Verbonden");
                }
            });
        }
    }

    ui.separator();

    // Direct printer control buttons
    ui.label(egui::RichText::new("Directe bediening").strong());
    ui.horizontal_wrapped(|ui| {
        if ui.button("↓ 1 regel").clicked() {
            state.send_single_command(Sp300Command::LineFeed, "1 regel doorvoeren");
        }
        if ui.button("Pieptoon").clicked() {
            state.send_single_command(Sp300Command::SoundBuzzer, "Zoemer (<RS>)");
        }
        if ui.button("Initialiseren").clicked() {
            state.send_single_command(Sp300Command::Initialize, "Initialiseren (ESC @)");
        }
        if ui.button("Buffer wissen").clicked() {
            state.send_single_command(Sp300Command::CancelAndInit, "Buffer wissen (<CAN>)");
        }
        if profile.has_auto_cutter && ui.button("Snijden").clicked() {
            state.send_single_command(
                Sp300Command::AutoCut { partial: true },
                "Auto-cutter (ESC d 1)",
            );
        }
    });

    ui.horizontal(|ui| {
        ui.label("Doorvoeren:");
        ui.add(egui::DragValue::new(&mut state.feed_n_lines).range(1..=30).suffix(" reg."));
        if ui.button("Uitvoeren").clicked() {
            let n = state.feed_n_lines;
            state.send_single_command(Sp300Command::FeedLines(n), &format!("{n} regels doorvoeren"));
        }
    });

    ui.separator();

    // Live <ENQ> Status monitor
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Printerstatus (<ENQ>)").strong());
        if ui.small_button("Peilen").clicked() {
            state.poll_status();
        }
    });

    let st = state.last_status;
    let status_color = if st.has_error() {
        egui::Color32::from_rgb(240, 100, 90)
    } else {
        egui::Color32::from_rgb(100, 210, 120)
    };
    ui.colored_label(status_color, format!("● {}", st.summary_nl()));

    egui::Grid::new("status_leds_grid")
        .num_columns(2)
        .spacing([12.0, 2.0])
        .show(ui, |ui| {
            status_led(ui, "Papier op", st.paper_empty, true);
            status_led(ui, "Mechanische fout", st.mechanical_error, true);
            ui.end_row();
            status_led(ui, "Buffer leeg", st.buffer_empty, false);
            status_led(ui, "Buffer overloop", st.buffer_overflow, true);
            ui.end_row();
            status_led(ui, "Pariteitsfout", st.parity_error, true);
            status_led(ui, "Framing-fout", st.framing_error, true);
            ui.end_row();
        });

    ui.separator();
    ui.label(egui::RichText::new("Logboek").strong());
    ui.weak(&state.last_feedback);
    if state.mode == ConnectionMode::VirtualMock {
        egui::ScrollArea::vertical()
            .id_salt("mock_log_scroll")
            .max_height(130.0)
            .show(ui, |ui| {
                for line in state.mock_transport.log.iter().rev().take(20) {
                    ui.label(egui::RichText::new(line).small().monospace());
                }
            });
    }
}

fn status_led(ui: &mut egui::Ui, label: &str, active: bool, is_error: bool) {
    let color = if active {
        if is_error {
            egui::Color32::from_rgb(240, 95, 85)
        } else {
            egui::Color32::from_rgb(100, 210, 120)
        }
    } else {
        egui::Color32::from_gray(110)
    };
    ui.horizontal(|ui| {
        ui.colored_label(color, if active { "●" } else { "○" });
        ui.label(egui::RichText::new(label).small());
    });
}
