use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use super::model::{
    DividerBlock, DividerStyle, Document, DocumentBlock, ImageBlock, KeyValueBlock, MarkdownBlock,
    NonogramBlock, PrinterAction, PuzzleBlock, SudokuBlock, SuguruBlock, TextAlign, TextBlock,
    TextStyle,
};
use crate::protocol::commands::FontKind;
use crate::protocol::custom_chars::CustomGlyphBank;
use crate::protocol::graphics::{DitherAlgorithm, GraphicsDensity, ImageProcessOptions};
use crate::puzzles::registry::PuzzleKind;
use crate::puzzles::sudoku::SudokuDifficulty;
use crate::puzzles::suguru::SuguruDifficulty;

/// Generate a crisp built-in star/gradient test PNG image so users can test dithering immediately.
pub fn demo_test_image_block() -> ImageBlock {
    let w = 160u32;
    let h = 64u32;
    let mut img = RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]));

    // Draw border + subtle gradient + star-like geometric emblem
    for y in 0..h {
        for x in 0..w {
            if x < 2 || x >= w - 2 || y < 2 || y >= h - 2 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
                continue;
            }
            let cx = x as f32 - (w as f32 / 2.0);
            let cy = y as f32 - (h as f32 / 2.0);
            let dist = (cx * cx + cy * cy).sqrt();
            if dist < 24.0 {
                let angle = cy.atan2(cx);
                let star_r = 16.0 + 8.0 * (5.0 * angle).cos();
                if dist < star_r {
                    let shade = ((dist / 24.0) * 90.0) as u8;
                    img.put_pixel(x, y, Rgba([shade, shade, shade, 255]));
                }
            } else {
                // Smooth horizontal gradient on left/right sides for dithering demonstration
                let g = (((x as f32 / w as f32) * 190.0) + 55.0).clamp(0.0, 255.0) as u8;
                if y >= 12 && y < h - 12 && (x < 48 || x >= w - 48) {
                    img.put_pixel(x, y, Rgba([g, g, g, 255]));
                }
            }
        }
    }

    let mut png_bytes = Vec::new();
    let dyn_img = DynamicImage::ImageRgba8(img);
    let _ = dyn_img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png);

    let mut block = ImageBlock::from_bytes("voorbeeld-ster.png", &png_bytes)
        .expect("built-in demo PNG is valid");
    block.options = ImageProcessOptions {
        density: GraphicsDensity::Single,
        dither: DitherAlgorithm::FloydSteinberg,
        width_dots: 160,
        align: TextAlign::Center,
        ..Default::default()
    };
    block
}

/// Starter template 1: Complete Dutch receipt ("Kassabon").
pub fn template_kassabon() -> Document {
    Document {
        title: "Kassabon voorbeeld".into(),
        custom_chars: CustomGlyphBank::with_examples(),
        blocks: vec![
            DocumentBlock::Text(TextBlock {
                text: "KOFFIEBAR DE STER".into(),
                align: TextAlign::Center,
                style: TextStyle {
                    double_width: true,
                    emphasized: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            DocumentBlock::Text(TextBlock {
                text: "Hoofdstraat 42, Utrecht\nTel: 030-555-0199".into(),
                align: TextAlign::Center,
                font: FontKind::Font5x9TwoPulse,
                ..Default::default()
            }),
            DocumentBlock::Divider(DividerBlock {
                style: DividerStyle::Double,
                emphasized: false,
            }),
            DocumentBlock::KeyValue(KeyValueBlock {
                left: "2x Cappuccino".into(),
                right: "EUR 7,50".into(),
                fill_char: '.',
                ..Default::default()
            }),
            DocumentBlock::KeyValue(KeyValueBlock {
                left: "1x Appeltaart".into(),
                right: "EUR 4,25".into(),
                fill_char: '.',
                ..Default::default()
            }),
            DocumentBlock::KeyValue(KeyValueBlock {
                left: "1x Verse muntthee".into(),
                right: "EUR 3,25".into(),
                fill_char: '.',
                ..Default::default()
            }),
            DocumentBlock::Divider(DividerBlock {
                style: DividerStyle::Dashed,
                emphasized: false,
            }),
            DocumentBlock::KeyValue(KeyValueBlock {
                left: "TOTAAL (incl. BTW)".into(),
                right: "EUR 15,00".into(),
                fill_char: ' ',
                emphasized: true,
                ..Default::default()
            }),
            DocumentBlock::Feed { lines: 1 },
            DocumentBlock::Text(TextBlock {
                text: "Bedankt voor uw bezoek!".into(),
                align: TextAlign::Center,
                style: TextStyle {
                    underline: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            DocumentBlock::Text(TextBlock {
                text: "!!!".into(),
                align: TextAlign::Center,
                style: TextStyle {
                    use_custom_charset: true,
                    double_width: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            DocumentBlock::Action {
                action: PrinterAction::Buzzer,
            },
        ],
        ..Default::default()
    }
}

/// Starter template 2: Full showcase of all Star SP300 styles + demo image.
pub fn template_stijltest() -> Document {
    Document {
        title: "SP300 Stijltest".into(),
        custom_chars: CustomGlyphBank::with_examples(),
        blocks: vec![
            DocumentBlock::Text(TextBlock {
                text: "SP300 STIJLTEST".into(),
                align: TextAlign::Center,
                style: TextStyle {
                    double_width: true,
                    double_height: true,
                    emphasized: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            DocumentBlock::Divider(DividerBlock {
                style: DividerStyle::SolidLine,
                emphasized: false,
            }),
            DocumentBlock::Text(TextBlock {
                text: "Normaal 7x9 lettertype (café, één, ö, ü)".into(),
                ..Default::default()
            }),
            DocumentBlock::Text(TextBlock {
                text: "Smal 5x9 lettertype (meer kolommen per regel!)".into(),
                font: FontKind::Font5x9TwoPulse,
                ..Default::default()
            }),
            DocumentBlock::Text(TextBlock {
                text: "Vet / benadrukt (ESC E)".into(),
                style: TextStyle {
                    emphasized: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            DocumentBlock::Text(TextBlock {
                text: "Onderstreept & Bovenstreept".into(),
                style: TextStyle {
                    underline: true,
                    upperline: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            DocumentBlock::Text(TextBlock {
                text: " GEMARKEERD (ESC 4) ".into(),
                align: TextAlign::Center,
                style: TextStyle {
                    highlighted: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            DocumentBlock::Text(TextBlock {
                text: "Ondersteboven (<SI>)".into(),
                align: TextAlign::Center,
                inverted: true,
                ..Default::default()
            }),
            DocumentBlock::Image(demo_test_image_block()),
            DocumentBlock::Divider(DividerBlock {
                style: DividerStyle::Stars,
                emphasized: true,
            }),
            DocumentBlock::Markdown(MarkdownBlock {
                name: "markdown-test.md".into(),
                source: "## Markdown-test\nTekst met **vet**, *cursief* en `code`.\n- Eerste punt\n- Tweede punt\n> Een kort citaat op bonpapier.".into(),
                font: FontKind::Font5x9TwoPulse,
            }),
            DocumentBlock::Divider(DividerBlock {
                style: DividerStyle::Dashed,
                emphasized: false,
            }),
            DocumentBlock::Sudoku(SudokuBlock {
                title: "SUDOKU".into(),
                show_header_text: true,
                difficulty: SudokuDifficulty::Medium,
                include_solution: false,
                hide_in_preview: false,
                fixed_seed: true,
                seed: 12345,
            }),
            DocumentBlock::Feed { lines: 1 },
            DocumentBlock::Suguru(SuguruBlock {
                title: "SUGURU".into(),
                show_header_text: true,
                size: 6,
                difficulty: SuguruDifficulty::Medium,
                include_solution: false,
                hide_in_preview: false,
                fixed_seed: true,
                seed: 23456,
            }),
            DocumentBlock::Feed { lines: 1 },
            DocumentBlock::Nonogram(NonogramBlock {
                title: "NONOGRAM".into(),
                show_header_text: true,
                size: 8,
                include_solution: false,
                hide_in_preview: false,
                fixed_seed: true,
                seed: 34567,
            }),
        ],
        ..Default::default()
    }
}

/// Starter template 3: Big alert / banner.
pub fn template_banner() -> Document {
    Document {
        title: "Melding / Banner".into(),
        custom_chars: CustomGlyphBank::with_examples(),
        blocks: vec![
            DocumentBlock::Divider(DividerBlock {
                style: DividerStyle::BlockBar,
                emphasized: false,
            }),
            DocumentBlock::Feed { lines: 1 },
            DocumentBlock::Text(TextBlock {
                text: "LET OP!".into(),
                align: TextAlign::Center,
                style: TextStyle {
                    double_width: true,
                    double_height: true,
                    emphasized: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            DocumentBlock::Feed { lines: 1 },
            DocumentBlock::Text(TextBlock {
                text: "Bestelling #1042 is klaar om op te halen bij de balie.".into(),
                align: TextAlign::Center,
                ..Default::default()
            }),
            DocumentBlock::Feed { lines: 1 },
            DocumentBlock::Divider(DividerBlock {
                style: DividerStyle::BlockBar,
                emphasized: false,
            }),
            DocumentBlock::Action {
                action: PrinterAction::Buzzer,
            },
        ],
        ..Default::default()
    }
}

/// Starter template 4: Printable Sudoku puzzle receipt with header & footer text.
pub fn template_sudoku() -> Document {
    Document {
        title: "Sudoku-puzzel".into(),
        custom_chars: CustomGlyphBank::with_examples(),
        blocks: vec![
            DocumentBlock::Text(TextBlock {
                text: "SUDOKU".into(),
                align: TextAlign::Center,
                style: TextStyle {
                    double_width: true,
                    emphasized: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            DocumentBlock::Text(TextBlock {
                text: "Vul elke rij, kolom en 3x3 vak met 1 t/m 9.".into(),
                align: TextAlign::Center,
                font: FontKind::Font5x9TwoPulse,
                ..Default::default()
            }),
            DocumentBlock::Divider(DividerBlock {
                style: DividerStyle::Dashed,
                emphasized: false,
            }),
            DocumentBlock::Puzzle(PuzzleBlock {
                kind: PuzzleKind::Sudoku,
                show_header_text: false,
                ..Default::default()
            }),
            DocumentBlock::Feed { lines: 1 },
            DocumentBlock::Text(TextBlock {
                text: "Veel puzzelplezier!".into(),
                align: TextAlign::Center,
                style: TextStyle {
                    emphasized: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
        ],
        ..Default::default()
    }
}

/// Starter template 5: Project README.md embedded live as a Markdown block.
pub fn template_readme() -> Document {
    Document {
        title: "README.md".into(),
        custom_chars: CustomGlyphBank::with_examples(),
        blocks: vec![DocumentBlock::Markdown(MarkdownBlock {
            name: "README.md".into(),
            source: include_str!("../../README.md").to_string(),
            font: FontKind::Font5x9TwoPulse,
        })],
        ..Default::default()
    }
}
