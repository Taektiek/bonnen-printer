pub mod document;
pub mod protocol;
pub mod puzzles;
pub mod simulator;
pub mod transport;
pub mod ui;

use std::path::PathBuf;

use eframe::egui;

use crate::document::compiler::compile_document;
use crate::document::profile::PrinterProfile;
use crate::document::templates::{template_kassabon, template_stijltest, template_sudoku};
use crate::simulator::canvas::simulate_commands;
use crate::ui::app::{BonnenPrinterApp, RightTab, StartupOptions};

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut startup = StartupOptions::default();
    let mut fullscreen = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--fullscreen" => {
                fullscreen = true;
                i += 1;
            }
            "--template" if i + 1 < args.len() => {
                startup.initial_template = Some(args[i + 1].clone());
                i += 2;
            }
            "--tab" if i + 1 < args.len() => {
                startup.initial_tab = match args[i + 1].as_str() {
                    "glyphs" => Some(RightTab::CustomChars),
                    "inspector" => Some(RightTab::Inspector),
                    _ => Some(RightTab::Printer),
                };
                i += 2;
            }
            "--block" if i + 1 < args.len() => {
                startup.initial_block = args[i + 1].parse().ok();
                i += 2;
            }
            "--hide-tools" => {
                startup.hide_tools = true;
                i += 1;
            }
            "--workspace" if i + 1 < args.len() => {
                startup.initial_workspace = Some(match args[i + 1].as_str() {
                    "puzzles" | "puzzels" => crate::ui::app::Workspace::Puzzles,
                    _ => crate::ui::app::Workspace::Editor,
                });
                i += 2;
            }
            "--screenshot" if i + 1 < args.len() => {
                startup.screenshot_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--render-strip" if i + 2 < args.len() => {
                let tpl = &args[i + 1];
                let out_path = PathBuf::from(&args[i + 2]);
                let doc = match tpl.as_str() {
                    "kassabon" => template_kassabon(),
                    "sudoku" => template_sudoku(),
                    _ => template_stijltest(),
                };
                let profile = PrinterProfile::default();
                let compiled = compile_document(&doc, &profile);
                let paper = simulate_commands(&compiled.commands, &profile);
                let (w, h, rgba) = paper.render_rgba();
                if let Some(parent) = out_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                    let _ = buf.save(&out_path);
                }
                return Ok(());
            }
            _ => i += 1,
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bonnen-printer — Star SP300 WYSIWYG Studio")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([960.0, 620.0])
            .with_fullscreen(fullscreen),
        ..Default::default()
    };

    eframe::run_native(
        "Bonnen-printer (Star SP300)",
        options,
        Box::new(move |cc| Ok(Box::new(BonnenPrinterApp::new(cc, startup)))),
    )
}
