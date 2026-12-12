pub mod codepage;
pub mod commands;
pub mod custom_chars;
pub mod decoder;
pub mod graphics;
pub mod math;
pub mod status;
pub mod wikipedia;

#[cfg(test)]
mod tests {
    use super::codepage::{CodePage, decode_byte, encode_text};
    use super::commands::{
        DownloadCharPayload, FontKind, InternationalCharset, Sp300Command, encode_stream,
    };
    use super::decoder::decode_stream;
    use super::status::PrinterStatus;

    #[test]
    fn test_basic_esc_commands_match_manual() {
        assert_eq!(Sp300Command::Initialize.to_bytes(), vec![0x1B, 0x40]);
        assert_eq!(
            Sp300Command::SelectFont(FontKind::Font7x9HalfDot).to_bytes(),
            vec![0x1B, 0x4D]
        );
        assert_eq!(
            Sp300Command::SelectFont(FontKind::Font5x9TwoPulse).to_bytes(),
            vec![0x1B, 0x50]
        );
        assert_eq!(
            Sp300Command::SelectFont(FontKind::Font5x9ThreePulse).to_bytes(),
            vec![0x1B, 0x3A]
        );
        assert_eq!(Sp300Command::SetEmphasized(true).to_bytes(), vec![0x1B, 0x45]);
        assert_eq!(Sp300Command::SetEmphasized(false).to_bytes(), vec![0x1B, 0x46]);
        assert_eq!(Sp300Command::SetUnderline(true).to_bytes(), vec![0x1B, 0x2D, 0x31]);
        assert_eq!(Sp300Command::SetUpperline(true).to_bytes(), vec![0x1B, 0x5F, 0x31]);
        assert_eq!(Sp300Command::SetHighlighted(true).to_bytes(), vec![0x1B, 0x34]);
        assert_eq!(Sp300Command::SetInverted(true).to_bytes(), vec![0x0F]);
        assert_eq!(Sp300Command::SetInverted(false).to_bytes(), vec![0x12]);
        assert_eq!(Sp300Command::SetLeftMargin(4).to_bytes(), vec![0x1B, 0x6C, 0x04]);
        assert_eq!(Sp300Command::SetRightMargin(36).to_bytes(), vec![0x1B, 0x51, 0x24]);
        assert_eq!(Sp300Command::SoundBuzzer.to_bytes(), vec![0x1E]);
        assert_eq!(Sp300Command::CancelAndInit.to_bytes(), vec![0x18]);
    }

    #[test]
    fn test_manual_page_43_esc_k_example() {
        let train_bytes = vec![
            0x01, 0x1E, 0x3E, 0x5F, 0x1F, 0x5E, 0x1E, 0x3F, 0x2F, 0x3E, 0x3E, 0x02, 0x02, 0x3E,
            0x3E, 0x2F, 0x2F, 0x3E, 0x2E, 0x2E, 0x3E, 0x2E, 0x2E, 0x3E, 0x2F, 0x2F, 0x3E, 0x3E,
            0x02, 0x02,
        ];
        let encoded = Sp300Command::BitImageSingleDensity(train_bytes.clone()).to_bytes();
        assert_eq!(&encoded[0..4], &[0x1B, 0x4B, 0x1E, 0x00]);
        assert_eq!(&encoded[4..], train_bytes.as_slice());
    }

    #[test]
    fn test_manual_page_48_download_char_example() {
        let cmd = Sp300Command::DefineDownloadChars {
            first: 0x21,
            last: 0x23,
            chars: vec![
                DownloadCharPayload {
                    m0: 0x80,
                    columns: vec![0xA0, 0x00, 0xA0, 0x1F, 0xA0, 0x00, 0xA0],
                },
                DownloadCharPayload {
                    m0: 0x80,
                    columns: vec![0x98, 0x64, 0x82, 0x01, 0x82, 0x64, 0x98],
                },
                DownloadCharPayload {
                    m0: 0x80,
                    columns: vec![0x3C, 0x42, 0xA5, 0x00, 0xA5, 0x42, 0x3C],
                },
            ],
        };
        let expected = vec![
            0x1B, 0x26, 0x00, 0x21, 0x23, 0x80, 0xA0, 0x00, 0xA0, 0x1F, 0xA0, 0x00, 0xA0, 0x80,
            0x98, 0x64, 0x82, 0x01, 0x82, 0x64, 0x98, 0x80, 0x3C, 0x42, 0xA5, 0x00, 0xA5, 0x42,
            0x3C,
        ];
        assert_eq!(cmd.to_bytes(), expected);
    }

    #[test]
    fn test_codepage_dutch_and_fallbacks() {
        let res = encode_text(CodePage::UsaEurope, InternationalCharset::Usa, "Café €12,50");
        // 'C','a','f', 0xB0 ('é'), ' ', 'E','U','R','1','2',',','5','0'
        assert_eq!(
            res.bytes,
            vec![b'C', b'a', b'f', 0xB0, b' ', b'E', b'U', b'R', b'1', b'2', b',', b'5', b'0']
        );
        assert_eq!(res.fallbacks.len(), 1);
        assert_eq!(res.fallbacks[0].0, '€');
        assert_eq!(decode_byte(CodePage::UsaEurope, InternationalCharset::Usa, 0xB0), 'é');
    }

    #[test]
    fn test_status_byte_roundtrip() {
        let st = PrinterStatus::from_byte(0b0010_1000);
        assert!(st.paper_empty);
        assert!(st.buffer_empty);
        assert!(!st.mechanical_error);
        assert!(st.has_error());
        assert_eq!(st.to_byte(), 0b0010_1000);
    }

    #[test]
    fn test_decoder_recognizes_stream() {
        let stream = encode_stream(&[
            Sp300Command::Initialize,
            Sp300Command::SetEmphasized(true),
            Sp300Command::RawBytes(b"Hallo".to_vec()),
            Sp300Command::LineFeed,
            Sp300Command::SoundBuzzer,
        ]);
        let ops = decode_stream(&stream);
        assert_eq!(ops.len(), 5);
        assert_eq!(ops[0].mnemonic, "ESC @");
        assert_eq!(ops[1].mnemonic, "ESC E");
        assert!(ops[2].description_nl.contains("Hallo"));
        assert_eq!(ops[3].mnemonic, "<LF>");
        assert_eq!(ops[4].mnemonic, "<RS>");
    }

    #[test]
    fn test_double_density_never_has_adjacent_horizontal_dots() {
        use super::graphics::{DitherAlgorithm, GraphicsDensity, ImageProcessOptions, rasterize_image};
        use image::{DynamicImage, Rgba, RgbaImage};

        // Solid black 40x16 image
        let img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(40, 16, Rgba([0, 0, 0, 255])));
        let opts = ImageProcessOptions {
            density: GraphicsDensity::Double,
            dither: DitherAlgorithm::Threshold,
            width_dots: 100,
            ..Default::default()
        };
        let raster = rasterize_image(&img, &opts);
        assert!(!raster.bands.is_empty());
        for band in &raster.bands {
            for pair in band.windows(2) {
                assert_eq!(
                    pair[0] & pair[1],
                    0,
                    "Double density band has horizontally overlapping dots: {:08b} & {:08b}",
                    pair[0],
                    pair[1]
                );
            }
        }
    }

    #[test]
    fn test_custom_glyph_7x9_enforces_no_adjacent_dots_and_ram_limit() {
        use super::custom_chars::{CustomGlyph, CustomGlyphBank, MAX_CUSTOM_CHARS};

        let mut g = CustomGlyph::new(b'!', "Test");
        g.set_dot_enforced(2, 0, true);
        assert!(g.get_dot(2, 0));
        // Setting adjacent dot (3, 0) must clear (2, 0)
        g.set_dot_enforced(3, 0, true);
        assert!(!g.get_dot(2, 0));
        assert!(g.get_dot(3, 0));

        let mut bank = CustomGlyphBank::default();
        for i in 0..MAX_CUSTOM_CHARS {
            assert!(bank.add_glyph(CustomGlyph::new(0x21 + i as u8, "G")).is_ok());
        }
        assert!(bank.add_glyph(CustomGlyph::new(0x40, "Overflow")).is_err());
    }

    #[test]
    fn test_typst_and_latex_math_rendering_and_compilation() {
        use super::math::{MathSyntax, render_math_to_image};
        use crate::document::compiler::compile_document;
        use crate::document::model::{Document, DocumentBlock, MathBlock};
        use crate::document::profile::PrinterProfile;
        use crate::simulator::canvas::simulate_commands;

        // Test Typst rendering
        let typst_img = render_math_to_image(
            MathSyntax::Typst,
            "integral_0^infinity e^(-x^2) dif x = sqrt(pi) / 2",
            true,
            160,
        )
        .expect("Typst math render should succeed");
        assert!(typst_img.width() > 20 && typst_img.height() > 10);

        // Test LaTeX rendering
        let latex_img = render_math_to_image(
            MathSyntax::Latex,
            r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}",
            true,
            160,
        )
        .expect("LaTeX math render should succeed");
        assert!(latex_img.width() > 20 && latex_img.height() > 10);

        // Test full compile + dot-matrix simulation of both math blocks
        let doc = Document {
            title: "Wiskunde test".into(),
            blocks: vec![
                DocumentBlock::Math(MathBlock {
                    syntax: MathSyntax::Typst,
                    formula: "e^(i pi) + 1 = 0".into(),
                    ..Default::default()
                }),
                DocumentBlock::Math(MathBlock {
                    syntax: MathSyntax::Latex,
                    formula: r"e^{i\pi} + 1 = 0".into(),
                    ..Default::default()
                }),
            ],
            ..Default::default()
        };
        let profile = PrinterProfile::default();
        let compiled = compile_document(&doc, &profile);
        assert!(compiled.warnings.is_empty(), "Warnings: {:?}", compiled.warnings);
        let paper = simulate_commands(&compiled.commands, &profile);
        assert!(paper.ink.iter().any(|&v| v > 0));
    }

    #[test]
    fn test_wikipedia_url_and_json_parsing() {
        use super::wikipedia::{parse_mediawiki_extract_json, parse_wikipedia_input};

        let (lang, title) =
            parse_wikipedia_input("https://en.wikipedia.org/wiki/Dot_matrix_printing", "nl");
        assert_eq!(lang, "en");
        assert_eq!(title, "Dot matrix printing");

        let (lang2, title2) = parse_wikipedia_input("Matrixprinter", "nl");
        assert_eq!(lang2, "nl");
        assert_eq!(title2, "Matrixprinter");

        let sample_json = r#"{
            "query": {
                "pages": {
                    "123": {
                        "title": "Matrixprinter",
                        "extract": "Een matrixprinter is een printer.\n\n== Geschiedenis ==\nOntwikkeld in de jaren 70.\n\n== Zie ook ==\nLaserprinter"
                    }
                }
            }
        }"#;
        let art = parse_mediawiki_extract_json(sample_json, "nl", 5).expect("parse");
        assert_eq!(art.title, "Matrixprinter");
        assert!(art.markdown_body.contains("## Geschiedenis"));
        assert!(!art.markdown_body.contains("Laserprinter"));
    }
}
