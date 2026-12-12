pub mod document;
pub mod protocol;
pub mod puzzles;
pub mod simulator;
pub mod transport;
pub mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bonnen-printer — Star SP300 WYSIWYG Studio")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([960.0, 620.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Bonnen-printer (Star SP300)",
        options,
        Box::new(|cc| Ok(Box::new(ui::app::BonnenPrinterApp::new(cc)))),
    )
}
