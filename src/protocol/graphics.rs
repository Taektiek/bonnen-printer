use image::DynamicImage;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};

use crate::document::model::TextAlign;

/// Bit-image density modes on the Star SP300 (Manual pp. 42-44).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GraphicsDensity {
    /// 8-dot single density (`ESC K`, max 200 full-dot columns).
    #[default]
    Single,
    /// 8-dot double density (`ESC L`, max 400 half-dot columns, no horizontally adjacent dots).
    Double,
}

impl GraphicsDensity {
    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Single => "Enkele dichtheid (ESC K, max 200 dots)",
            Self::Double => "Dubbele dichtheid (ESC L, max 400 half-dots)",
        }
    }

    pub fn max_width(self) -> u32 {
        match self {
            Self::Single => 200,
            Self::Double => 400,
        }
    }
}

/// Dithering algorithms for converting images to 1-bit dot-matrix graphics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DitherAlgorithm {
    Threshold,
    #[default]
    FloydSteinberg,
    Atkinson,
    Bayer4x4,
}

impl DitherAlgorithm {
    pub const ALL: [DitherAlgorithm; 4] = [
        Self::Threshold,
        Self::FloydSteinberg,
        Self::Atkinson,
        Self::Bayer4x4,
    ];

    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Threshold => "Drempelwaarde (Zwart/Wit)",
            Self::FloydSteinberg => "Floyd-Steinberg (Foutdiffusie)",
            Self::Atkinson => "Atkinson (Hoog contrast / retro)",
            Self::Bayer4x4 => "Bayer 4×4 (Geordend raster)",
        }
    }
}

/// Full set of image processing parameters exposed in the GUI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageProcessOptions {
    pub density: GraphicsDensity,
    pub dither: DitherAlgorithm,
    /// Target width in printer dot columns (1..=200 for Single, 1..=400 for Double).
    pub width_dots: u32,
    /// Brightness adjustment (-100..=100).
    pub brightness: i32,
    /// Contrast adjustment (-100..=100).
    pub contrast: i32,
    /// Threshold (0..=255) used for binarization & error diffusion pivot.
    pub threshold: u8,
    pub invert: bool,
    pub align: TextAlign,
    /// Force unidirectional printing (`ESC U 1`) during image output for crisp vertical alignment.
    pub unidirectional: bool,
}

impl Default for ImageProcessOptions {
    fn default() -> Self {
        Self {
            density: GraphicsDensity::Single,
            dither: DitherAlgorithm::FloydSteinberg,
            width_dots: 180,
            brightness: 0,
            contrast: 0,
            threshold: 128,
            invert: false,
            align: TextAlign::Center,
            unidirectional: true,
        }
    }
}

/// Processed 1-bit image ready for SP300 band output.
#[derive(Debug, Clone)]
pub struct RasterizedImage {
    pub width: usize,
    pub height: usize,
    pub density: GraphicsDensity,
    /// Horizontal 8-dot strips. Each band has `<= max_width` bytes where MSB (bit 7) is top pin 1.
    pub bands: Vec<Vec<u8>>,
}

const BAYER_4X4: [[f32; 4]; 4] = [
    [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
    [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
    [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
    [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
];

/// Convert a `DynamicImage` into SP300 8-dot-high bit-image bands.
pub fn rasterize_image(img: &DynamicImage, opts: &ImageProcessOptions) -> RasterizedImage {
    let max_w = opts.density.max_width();
    let target_w = opts.width_dots.clamp(1, max_w);

    // Account for double-density half-dot horizontal pitch (2x horizontal resolution vs vertical)
    let aspect_h_scale = match opts.density {
        GraphicsDensity::Single => 1.0_f32,
        GraphicsDensity::Double => 0.5_f32,
    };
    let orig_w = img.width().max(1) as f32;
    let orig_h = img.height().max(1) as f32;
    let target_h = ((orig_h / orig_w) * (target_w as f32) * aspect_h_scale)
        .round()
        .max(1.0) as u32;

    let resized = img.resize_exact(target_w, target_h, FilterType::Lanczos3);
    let rgba = resized.to_rgba8();

    let w = target_w as usize;
    let h = target_h as usize;

    // 1. Convert to float luminance [0.0..255.0], compositing alpha over white paper.
    let contrast_factor = {
        let c = opts.contrast.clamp(-100, 100) as f32 * 2.55;
        (259.0 * (c + 255.0)) / (255.0 * (259.0 - c))
    };
    let brightness_offset = opts.brightness.clamp(-100, 100) as f32 * 2.55;

    let mut lum = vec![255.0_f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = rgba.get_pixel(x as u32, y as u32);
            let alpha = p[3] as f32 / 255.0;
            let gray = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            // Composite against white paper (255)
            let mut v = gray * alpha + 255.0 * (1.0 - alpha);
            v = contrast_factor * (v - 128.0) + 128.0 + brightness_offset;
            v = v.clamp(0.0, 255.0);
            if opts.invert {
                v = 255.0 - v;
            }
            lum[y * w + x] = v;
        }
    }

    // 2. Dither into 1-bit `dots[y * w + x]` (true = ink dot / black).
    let thresh = opts.threshold as f32;
    let mut dots = vec![false; w * h];

    match opts.dither {
        DitherAlgorithm::Threshold => {
            for i in 0..(w * h) {
                dots[i] = lum[i] < thresh;
            }
        }
        DitherAlgorithm::Bayer4x4 => {
            for y in 0..h {
                for x in 0..w {
                    let bayer = (BAYER_4X4[y % 4][x % 4] - 0.5) * 180.0;
                    dots[y * w + x] = (lum[y * w + x] + bayer) < thresh;
                }
            }
        }
        DitherAlgorithm::FloydSteinberg => {
            for y in 0..h {
                for x in 0..w {
                    let idx = y * w + x;
                    let old = lum[idx];
                    let is_black = old < thresh;
                    dots[idx] = is_black;
                    let new_val = if is_black { 0.0 } else { 255.0 };
                    let err = old - new_val;
                    if x + 1 < w {
                        lum[idx + 1] += err * (7.0 / 16.0);
                    }
                    if y + 1 < h {
                        if x > 0 {
                            lum[(y + 1) * w + (x - 1)] += err * (3.0 / 16.0);
                        }
                        lum[(y + 1) * w + x] += err * (5.0 / 16.0);
                        if x + 1 < w {
                            lum[(y + 1) * w + (x + 1)] += err * (1.0 / 16.0);
                        }
                    }
                }
            }
        }
        DitherAlgorithm::Atkinson => {
            for y in 0..h {
                for x in 0..w {
                    let idx = y * w + x;
                    let old = lum[idx];
                    let is_black = old < thresh;
                    dots[idx] = is_black;
                    let new_val = if is_black { 0.0 } else { 255.0 };
                    let err = (old - new_val) / 8.0;
                    let offsets: [(isize, isize); 6] =
                        [(1, 0), (2, 0), (-1, 1), (0, 1), (1, 1), (0, 2)];
                    for (dx, dy) in offsets {
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        if nx >= 0 && (nx as usize) < w && ny >= 0 && (ny as usize) < h {
                            lum[ny as usize * w + nx as usize] += err;
                        }
                    }
                }
            }
        }
    }

    // 3. Enforce Star SP300 Double-Density hardware rule (Manual p. 44):
    //    Dots cannot be printed overlapping each other in the horizontal direction.
    if opts.density == GraphicsDensity::Double {
        for y in 0..h {
            for x in 1..w {
                if dots[y * w + (x - 1)] && dots[y * w + x] {
                    dots[y * w + x] = false;
                }
            }
        }
    }

    // 4. Compute horizontal alignment padding
    let head_w = max_w as usize;
    let left_pad = match opts.align {
        TextAlign::Left => 0,
        TextAlign::Center => head_w.saturating_sub(w) / 2,
        TextAlign::Right => head_w.saturating_sub(w),
    };

    // 5. Pack into 8-dot-tall vertical strips (Manual p. 42: D8/MSB = Dot 1 top, D1/LSB = Dot 8 bottom)
    let band_count = h.div_ceil(8);
    let mut bands = Vec::with_capacity(band_count);
    for band_idx in 0..band_count {
        let mut band = vec![0u8; (left_pad + w).min(head_w)];
        for x in 0..w {
            let dst_x = left_pad + x;
            if dst_x >= head_w {
                break;
            }
            let mut col_byte = 0u8;
            for bit in 0..8 {
                let y = band_idx * 8 + bit;
                if y < h && dots[y * w + x] {
                    col_byte |= 1 << (7 - bit);
                }
            }
            band[dst_x] = col_byte;
        }
        bands.push(band);
    }

    RasterizedImage {
        width: w,
        height: h,
        density: opts.density,
        bands,
    }
}
