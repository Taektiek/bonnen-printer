pub mod canvas;
pub mod font5x7;

#[cfg(test)]
mod tests {
    use super::canvas::simulate_commands;
    use crate::document::compiler::compile_document;
    use crate::document::model::{Document, DocumentBlock, PrinterAction, TextBlock, TextStyle};
    use crate::document::profile::PrinterProfile;

    #[test]
    fn test_simulator_renders_ink_and_markers() {
        let doc = Document {
            title: "SimTest".into(),
            blocks: vec![
                DocumentBlock::Text(TextBlock {
                    text: "Hallo SP300!".into(),
                    style: TextStyle {
                        emphasized: true,
                        underline: true,
                        ..Default::default()
                    },
                    ..Default::default()
                }),
                DocumentBlock::Action {
                    action: PrinterAction::Buzzer,
                },
            ],
            ..Default::default()
        };
        let profile = PrinterProfile::default();
        let compiled = compile_document(&doc, &profile);
        let paper = simulate_commands(&compiled.commands, &profile);

        assert!(paper.ink.iter().any(|&v| v > 0), "Simulator must render ink dots");
        assert_eq!(paper.markers.len(), 1);
        let (w, h, rgba) = paper.render_rgba();
        assert_eq!(rgba.len(), w * h * 4);
    }

    #[test]
    fn test_simulator_handles_very_long_document_without_crashing() {
        use super::canvas::MAX_PREVIEW_HEIGHT_DOTS;
        let long_text = "Dit is een lange regel tekst uit een Wikipedia-artikel.\n".repeat(2500);
        let doc = Document {
            title: "Lang artikel".into(),
            blocks: vec![DocumentBlock::Text(TextBlock {
                text: long_text,
                ..Default::default()
            })],
            ..Default::default()
        };
        let profile = PrinterProfile::default();
        let compiled = compile_document(&doc, &profile);
        let paper = simulate_commands(&compiled.commands, &profile);
        assert!(paper.truncated);
        assert_eq!(paper.height_dots, MAX_PREVIEW_HEIGHT_DOTS);
        let (w, h, rgba) = paper.render_rgba();
        assert_eq!(rgba.len(), w * h * 4);
    }
}
