//! Export the compiled print job as a PNG image (simulated paper render)
//! instead of sending it to the printer.

use crate::document::compiler::CompiledDocument;
use crate::document::profile::PrinterProfile;
use crate::simulator::canvas::simulate_commands;

use super::file_dialog::pick_save_file;

/// Render the compiled commands through the simulator to an RGBA image.
pub fn render_compiled_png(
    compiled: &CompiledDocument,
    profile: &PrinterProfile,
) -> Result<(u32, u32, Vec<u8>), String> {
    let paper = simulate_commands(&compiled.commands, profile);
    let (w, h, rgba) = paper.render_rgba();
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return Err("Simulatie leverde een leeg beeld op".into());
    }
    Ok((w as u32, h as u32, rgba))
}

/// Ask for a save location, render the compiled commands through the
/// simulator, and write the paper strip as a PNG. Returns the status message.
pub fn export_png(
    compiled: &CompiledDocument,
    profile: &PrinterProfile,
    dialog_title: &str,
    default_name: &str,
) -> Option<Result<String, String>> {
    let path = pick_save_file(dialog_title, default_name)?;
    let path = if path.extension().is_some_and(|e| e == "png") {
        path
    } else {
        path.with_extension("png")
    };
    let (w, h, rgba) = match render_compiled_png(compiled, profile) {
        Ok(v) => v,
        Err(e) => return Some(Err(e)),
    };
    let img = match image::RgbaImage::from_raw(w, h, rgba) {
        Some(img) => img,
        None => return Some(Err("Simulatie leverde een leeg beeld op".into())),
    };
    match img.save(&path) {
        Ok(()) => Some(Ok(format!(
            "PNG opgeslagen: {} ({}×{} px)",
            path.display(),
            w,
            h
        ))),
        Err(e) => Some(Err(format!("PNG wegschrijven mislukt: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::compiler::compile_document;
    use crate::document::model::{Document, DocumentBlock, PuzzleBlock};
    use crate::puzzles::registry::PuzzleKind;

    #[test]
    fn compiled_puzzle_renders_to_nonempty_png_pixels() {
        let doc = Document {
            title: "PNG export test".into(),
            blocks: vec![DocumentBlock::Puzzle(PuzzleBlock {
                kind: PuzzleKind::Sudoku,
                size: 9,
                seed: 42,
                ..Default::default()
            })],
            ..Default::default()
        };
        let profile = PrinterProfile::default();
        let compiled = compile_document(&doc, &profile);
        let (w, h, rgba) = render_compiled_png(&compiled, &profile).expect("must render");
        assert!(w > 0 && h > 0);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        // the simulated paper must contain ink somewhere
        let has_ink = rgba.chunks(4).any(|px| px[0] < 200 || px[1] < 200 || px[2] < 200);
        assert!(has_ink, "rendered PNG must contain printed dots");
        // and it must be encodable as PNG
        let img = image::RgbaImage::from_raw(w, h, rgba).unwrap();
        let mut bytes = Vec::new();
        use std::io::Cursor;
        img.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .expect("png encode");
        assert!(image::load_from_memory(&bytes).is_ok());
    }
}
