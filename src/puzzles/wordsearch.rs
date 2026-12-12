//! Word search (Woordzoeker): hide Dutch words in a letter grid and print the
//! grid as plain text plus the word list — the first puzzle using the registry's
//! `PuzzleRender::Text` path instead of a bitmap.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::grid::GridRenderer;
use super::rng::Rng;

/// Downloaded list of the most-used Dutch words (top 2000 of the 50k frequency
/// list, filtered to alphabetic words of 4–9 letters) — see assets/words-nl.txt.
static WORDS_NL: &str = include_str!("../../assets/words-nl.txt");

/// Small built-in fallback in case the asset is unavailable.
const WORDS_FALLBACK: &[&str] = &[
    "PRINTER", "KOFFIE", "MATRIX", "PAPIER", "KASSA", "BONNETJE", "REKENING", "STEMPEL",
    "TAART", "BEDRIJF", "WINKEL", "MUZIEK", "SCHOOL", "WERELD", "VRIEND",
];

fn word_pool() -> &'static [&'static str] {
    static POOL: OnceLock<Vec<&'static str>> = OnceLock::new();
    POOL.get_or_init(|| {
        let words: Vec<&str> = WORDS_NL
            .lines()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .collect();
        if words.len() >= 200 {
            words
        } else {
            WORDS_FALLBACK.to_vec()
        }
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordSearchPuzzle {
    pub size: usize,
    /// Row-major uppercase letters.
    pub grid: Vec<char>,
    pub words: Vec<String>,
    pub seed: u64,
}

static CACHE: OnceLock<Mutex<HashMap<(usize, u64), WordSearchPuzzle>>> = OnceLock::new();

pub fn generate_wordsearch_cached(size: usize, seed: u64) -> WordSearchPuzzle {
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(p) = g.get(&(size, seed)) {
            return p.clone();
        }
    }
    let p = generate_wordsearch(size, seed);
    if let Ok(mut g) = cache.lock() {
        if g.len() > 64 {
            g.clear();
        }
        g.insert((size, seed), p.clone());
    }
    p
}

const DIRS: [(isize, isize); 8] = [
    (0, 1),
    (0, -1),
    (1, 0),
    (-1, 0),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

pub fn generate_wordsearch(size: usize, seed: u64) -> WordSearchPuzzle {
    let n = size.clamp(8, 14);
    let mut rng = Rng::new(seed);

    let mut grid: Vec<char> = vec![' '; n * n];
    let mut words: Vec<String> = Vec::new();

    let mut candidates: Vec<&'static str> = word_pool()
        .iter()
        .copied()
        .filter(|w| w.chars().count() <= n)
        .collect();
    rng.shuffle(&mut candidates);
    let target = 6 + rng.gen_range(3); // 6..=8 words

    for word in candidates.iter().take(target) {
        let chars: Vec<char> = word.chars().collect();
        // try a few placements
        for _try in 0..40 {
            let (dr, dc) = DIRS[rng.gen_range(8)];
            let r0 = rng.gen_range(n) as isize;
            let c0 = rng.gen_range(n) as isize;
            let len = chars.len() as isize;
            let r1 = r0 + dr * (len - 1);
            let c1 = c0 + dc * (len - 1);
            if r1 < 0 || r1 >= n as isize || c1 < 0 || c1 >= n as isize {
                continue;
            }
            // overlap only allowed on matching letters
            let mut ok = true;
            for (i, ch) in chars.iter().enumerate() {
                let idx = (r0 + dr * i as isize) as usize * n + (c0 + dc * i as isize) as usize;
                if grid[idx] != ' ' && grid[idx] != *ch {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            for (i, ch) in chars.iter().enumerate() {
                let idx = (r0 + dr * i as isize) as usize * n + (c0 + dc * i as isize) as usize;
                grid[idx] = *ch;
            }
            words.push(word.to_string());
            break;
        }
    }

    // Fill blanks with random letters
    for cell in grid.iter_mut() {
        if *cell == ' ' {
            *cell = (b'A' + rng.gen_range(26) as u8) as char;
        }
    }

    WordSearchPuzzle {
        size: n,
        grid,
        words,
        seed,
    }
}

/// Text lines for printing: the letter grid (spaced) plus the word list.
pub fn render_wordsearch_lines(p: &WordSearchPuzzle, show_solution: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for r in 0..p.size {
        let mut line = String::new();
        for c in 0..p.size {
            if c > 0 {
                line.push(' ');
            }
            line.push(p.grid[r * p.size + c]);
        }
        lines.push(line);
    }
    if show_solution || !p.words.is_empty() {
        lines.push(String::new());
        lines.push("Woorden:".into());
        lines.push(p.words.join("  "));
    }
    lines
}

/// Bitmap thumbnail for the visual picker.
pub fn render_wordsearch_png(p: &WordSearchPuzzle, cell_px: u32) -> Vec<u8> {
    let mut g = GridRenderer::new(p.size, cell_px);
    for r in 0..p.size {
        for c in 0..p.size {
            g.glyph(r, c, p.grid[r * p.size + c]);
        }
    }
    g.to_png()
}
