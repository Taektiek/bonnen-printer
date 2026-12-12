pub mod compiler;
pub mod markdown;
pub mod model;
pub mod profile;
pub mod rules;
pub mod templates;

#[cfg(test)]
mod tests {
    use super::compiler::compile_document;
    use super::model::{
        DividerBlock, Document, DocumentBlock, KeyValueBlock, PrinterAction, TextBlock, TextStyle,
    };
    use super::profile::PrinterProfile;
    use super::rules::{StyleToggle, enforce_text_block_rules};
    use crate::protocol::commands::Sp300Command;

    #[test]
    fn test_hardware_rule_enforcement() {
        let mut tb = TextBlock {
            style: TextStyle {
                underline: true,
                upperline: true,
                ..Default::default()
            },
            inverted: true,
            ..Default::default()
        };
        // Turning on highlighted must clear underline, upperline, inverted
        tb.style.highlighted = true;
        enforce_text_block_rules(&mut tb, Some(StyleToggle::Highlighted));
        assert!(tb.style.highlighted);
        assert!(!tb.style.underline);
        assert!(!tb.style.upperline);
        assert!(!tb.inverted);

        // Turning on inverted must clear highlighted & double_height
        tb.style.double_height = true;
        tb.inverted = true;
        enforce_text_block_rules(&mut tb, Some(StyleToggle::Inverted));
        assert!(tb.inverted);
        assert!(!tb.style.highlighted);
        assert!(!tb.style.double_height);
    }

    #[test]
    fn test_document_json_roundtrip() {
        let doc = Document {
            title: "Testbon".into(),
            blocks: vec![
                DocumentBlock::Text(TextBlock::default()),
                DocumentBlock::KeyValue(KeyValueBlock::default()),
                DocumentBlock::Divider(DividerBlock::default()),
                DocumentBlock::Feed { lines: 2 },
                DocumentBlock::Action {
                    action: PrinterAction::Buzzer,
                },
            ],
            ..Default::default()
        };
        let json = doc.to_json_pretty().expect("serialize");
        let parsed = Document::from_json(&json).expect("deserialize");
        assert_eq!(doc, parsed);
    }

    #[test]
    fn test_compiler_respects_profile_auto_cutter_disabled() {
        let doc = Document {
            blocks: vec![DocumentBlock::Action {
                action: PrinterAction::AutoCut { partial: true },
            }],
            ..Default::default()
        };
        let mut profile = PrinterProfile::default();
        assert!(!profile.has_auto_cutter);

        let compiled = compile_document(&doc, &profile);
        assert!(!compiled.commands.contains(&Sp300Command::AutoCut { partial: true }));
        assert!(!compiled.warnings.is_empty());

        profile.has_auto_cutter = true;
        let compiled2 = compile_document(&doc, &profile);
        assert!(compiled2.commands.contains(&Sp300Command::AutoCut { partial: true }));
    }

    #[test]
    fn test_all_templates_compile_and_simulate() {
        use super::templates::{
            template_banner, template_kassabon, template_readme, template_stijltest,
            template_sudoku,
        };
        use crate::simulator::canvas::simulate_commands;

        let profile = PrinterProfile::default();
        for doc in [
            template_kassabon(),
            template_stijltest(),
            template_banner(),
            template_sudoku(),
            template_readme(),
        ] {
            let compiled = compile_document(&doc, &profile);
            assert!(!compiled.bytes.is_empty());
            let paper = simulate_commands(&compiled.commands, &profile);
            assert!(paper.ink.iter().any(|&v| v > 0));
        }
    }

    #[test]
    fn test_markdown_block_compiles_headings_and_inline_styles() {
        use super::model::MarkdownBlock;
        let doc = Document {
            title: "MD Test".into(),
            blocks: vec![DocumentBlock::Markdown(MarkdownBlock {
                name: "test.md".into(),
                source: "# Titel\n## Sub\nTekst met **vet**, *cursief*, `code` en [link](https://example.com).\n---\n- Een\n- Twee\n> Citaat".into(),
                ..Default::default()
            })],
            ..Default::default()
        };
        let profile = PrinterProfile::default();
        let compiled = compile_document(&doc, &profile);
        assert!(compiled.commands.contains(&Sp300Command::SetDoubleWidth(true)));
        assert!(compiled.commands.contains(&Sp300Command::SetEmphasized(true)));
        assert!(compiled.commands.contains(&Sp300Command::SetUnderline(true)));
        assert!(compiled.commands.contains(&Sp300Command::SetHighlighted(true)));
    }

    #[test]
    fn test_paper_length_estimation_cm_and_meters() {
        use super::compiler::format_paper_length_nl;

        assert_eq!(format_paper_length_nl(12.34), "~12,3 cm");
        assert_eq!(format_paper_length_nl(99.9), "~99,9 cm");
        assert_eq!(format_paper_length_nl(100.0), "~1,00 m");
        assert_eq!(format_paper_length_nl(245.0), "~2,45 m");

        // 6 lines at 1/6" = 1 inch = 2.54 cm (with end_feed_lines = 0)
        let mut profile = PrinterProfile::default();
        profile.end_feed_lines = 0;
        let doc = Document {
            blocks: vec![DocumentBlock::Feed { lines: 6 }],
            ..Default::default()
        };
        let compiled = compile_document(&doc, &profile);
        assert!((compiled.estimated_length_cm - 2.54).abs() < 0.01);
    }
}
