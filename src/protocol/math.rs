use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, GenericImageView, Rgba};
use serde::{Deserialize, Serialize};

/// Supported math typesetting syntaxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MathSyntax {
    Latex,
    #[default]
    Typst,
}

impl MathSyntax {
    pub fn label_nl(self) -> &'static str {
        match self {
            Self::Latex => "LaTeX",
            Self::Typst => "Typst",
        }
    }

    pub fn default_formula(self) -> &'static str {
        match self {
            Self::Latex => r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}",
            Self::Typst => "integral_0^infinity e^(-x^2) dif x = sqrt(pi) / 2",
        }
    }

    pub fn examples(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Latex => &[
                ("Gauss-integraal", r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}"),
                ("ABC-formule", r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}"),
                ("Sommatie", r"\sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}"),
                ("Euler", r"e^{i\pi} + 1 = 0"),
                ("Matrix", r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}"),
            ],
            Self::Typst => &[
                ("Gauss-integraal", "integral_0^infinity e^(-x^2) dif x = sqrt(pi) / 2"),
                ("ABC-formule", "x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)"),
                ("Sommatie", "sum_(n=1)^infinity 1 / n^2 = pi^2 / 6"),
                ("Euler", "e^(i pi) + 1 = 0"),
                ("Matrix", "mat(a, b; c, d)"),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    syntax: MathSyntax,
    formula: String,
    display_mode: bool,
    dpi: u32,
}

static RENDER_CACHE: OnceLock<Mutex<HashMap<CacheKey, Result<Vec<u8>, String>>>> = OnceLock::new();
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

fn make_temp_dir() -> Result<PathBuf, String> {
    let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("bonnen-printer-math-{pid}-{id}"));
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Kan tijdelijke map niet aanmaken: {e}"))?;
    Ok(dir)
}

/// Render a LaTeX or Typst math formula to a tightly-cropped `DynamicImage` (with caching).
pub fn render_math_to_image(
    syntax: MathSyntax,
    formula: &str,
    display_mode: bool,
    dpi: u32,
) -> Result<DynamicImage, String> {
    let trimmed = formula.trim();
    if trimmed.is_empty() {
        return Err("Formule is leeg.".into());
    }

    let key = CacheKey {
        syntax,
        formula: trimmed.to_string(),
        display_mode,
        dpi: dpi.clamp(72, 600),
    };

    let cache = RENDER_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(&key) {
            return match cached {
                Ok(png_bytes) => {
                    let img = image::load_from_memory(png_bytes)
                        .map_err(|e| format!("Gecachte PNG ongeldig: {e}"))?;
                    Ok(trim_white_margins(&img, 2))
                }
                Err(e) => Err(e.clone()),
            };
        }
    }

    let png_result = match syntax {
        MathSyntax::Typst => render_typst_png(trimmed, display_mode, key.dpi),
        MathSyntax::Latex => {
            // Try native `latex` + `dvipng` first; if TeX Live's `latex.fmt` isn't installed,
            // fall back transparently to our LaTeX → Typst translator + `typst`.
            match render_latex_png(trimmed, display_mode, key.dpi) {
                Ok(bytes) => Ok(bytes),
                Err(latex_err) => {
                    let converted = latex_to_typst(trimmed);
                    render_typst_png(&converted, display_mode, key.dpi).map_err(|typst_err| {
                        format!("{latex_err} (Typst-fallback mislukt: {typst_err})")
                    })
                }
            }
        }
    };

    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 128 {
            guard.clear();
        }
        guard.insert(key, png_result.clone());
    }

    let png_bytes = png_result?;
    let img = image::load_from_memory(&png_bytes)
        .map_err(|e| format!("Kan gerenderde formule-PNG niet laden: {e}"))?;
    Ok(trim_white_margins(&img, 2))
}

fn render_typst_png(formula: &str, display_mode: bool, dpi: u32) -> Result<Vec<u8>, String> {
    let dir = make_temp_dir()?;
    let input_path = dir.join("formula.typ");
    let output_path = dir.join("formula.png");

    let math_expr = if display_mode {
        format!("$ {formula} $")
    } else {
        format!("${formula}$")
    };
    let source = format!(
        "#set page(width: auto, height: auto, margin: 3pt, fill: white)\n\
         #set text(size: 14pt, fill: black)\n\
         {math_expr}\n"
    );

    std::fs::write(&input_path, source)
        .map_err(|e| format!("Kan Typst-bronbestand niet schrijven: {e}"))?;

    let output = Command::new("typst")
        .args([
            "compile",
            "--format",
            "png",
            "--ppi",
            &dpi.to_string(),
        ])
        .arg(&input_path)
        .arg(&output_path)
        .output();

    let result = match output {
        Ok(out) if out.status.success() => std::fs::read(&output_path)
            .map_err(|e| format!("Kan Typst-uitvoer niet lezen: {e}")),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let first_line = stderr.lines().next().unwrap_or("Onbekende Typst-fout");
            Err(format!("Typst-fout: {first_line}"))
        }
        Err(e) => Err(format!(
            "Kan 'typst' niet uitvoeren (is Typst geïnstalleerd?): {e}"
        )),
    };

    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn render_latex_png(formula: &str, display_mode: bool, dpi: u32) -> Result<Vec<u8>, String> {
    let dir = make_temp_dir()?;
    let tex_path = dir.join("formula.tex");
    let dvi_path = dir.join("formula.dvi");
    let png_path = dir.join("formula.png");

    let math_expr = if display_mode {
        format!("\\[\n{formula}\n\\]")
    } else {
        format!("${formula}$")
    };

    let source = format!(
        "\\documentclass[12pt]{{article}}\n\
         \\usepackage{{amsmath,amssymb,amsfonts}}\n\
         \\pagestyle{{empty}}\n\
         \\begin{{document}}\n\
         {math_expr}\n\
         \\end{{document}}\n"
    );

    std::fs::write(&tex_path, source)
        .map_err(|e| format!("Kan LaTeX-bronbestand niet schrijven: {e}"))?;

    let latex_out = Command::new("latex")
        .args(["-interaction=nonstopmode", "-halt-on-error", "-output-directory"])
        .arg(&dir)
        .arg(&tex_path)
        .output();

    let result = match latex_out {
        Ok(out) if out.status.success() => {
            let dvipng_out = Command::new("dvipng")
                .args(["-T", "tight", "-bg", "White", "-D", &dpi.to_string(), "-o"])
                .arg(&png_path)
                .arg(&dvi_path)
                .output();
            match dvipng_out {
                Ok(dout) if dout.status.success() => std::fs::read(&png_path)
                    .map_err(|e| format!("Kan dvipng-uitvoer niet lezen: {e}")),
                Ok(dout) => {
                    let stderr = String::from_utf8_lossy(&dout.stderr).trim().to_string();
                    Err(format!("dvipng-fout: {stderr}"))
                }
                Err(e) => Err(format!(
                    "Kan 'dvipng' niet uitvoeren (is TeX Live / dvipng geïnstalleerd?): {e}"
                )),
            }
        }
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let err_line = stdout
                .lines()
                .find(|l| l.starts_with('!'))
                .unwrap_or("Syntaxis- of compilatiefout in LaTeX");
            Err(format!("LaTeX-fout: {err_line}"))
        }
        Err(e) => Err(format!(
            "Kan 'latex' niet uitvoeren (is TeX Live geïnstalleerd?): {e}"
        )),
    };

    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// Crop excess pure-white borders from a rendered math image while keeping `pad` pixels around ink.
fn trim_white_margins(img: &DynamicImage, pad: u32) -> DynamicImage {
    let (w, h) = img.dimensions();
    let rgba = img.to_rgba8();

    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;

    for y in 0..h {
        for x in 0..w {
            let Rgba([r, g, b, a]) = *rgba.get_pixel(x, y);
            let is_ink = a > 20 && (r < 245 || g < 245 || b < 245);
            if is_ink {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if min_x > max_x || min_y > max_y {
        return img.clone();
    }

    let x0 = min_x.saturating_sub(pad);
    let y0 = min_y.saturating_sub(pad);
    let x1 = (max_x + pad + 1).min(w);
    let y1 = (max_y + pad + 1).min(h);

    img.crop_imm(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

/// Convert common LaTeX math expressions to Typst math syntax as a fast, zero-dependency
/// fallback when full `texlive-latex` (`latex.fmt`) is not installed.
pub fn latex_to_typst(input: &str) -> String {
    let mut s = input.to_string();

    // Matrix environments: \begin{pmatrix} a & b \\ c & d \end{pmatrix} -> mat(a, b; c, d)
    for (env, delim) in [
        ("pmatrix", "("),
        ("bmatrix", "["),
        ("Bmatrix", "{"),
        ("vmatrix", "|"),
        ("matrix", "#none"),
    ] {
        let start_tag = format!("\\begin{{{env}}}");
        let end_tag = format!("\\end{{{env}}}");
        while let Some(start) = s.find(&start_tag) {
            let body_start = start + start_tag.len();
            if let Some(rel_end) = s[body_start..].find(&end_tag) {
                let body = &s[body_start..body_start + rel_end];
                let rows: Vec<String> = body
                    .split("\\\\")
                    .map(|row| {
                        row.split('&')
                            .map(|cell| latex_to_typst(cell.trim()))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .collect();
                let mat_call = if delim == "(" {
                    format!("mat({})", rows.join("; "))
                } else {
                    format!("mat(delim: \"{delim}\", {})", rows.join("; "))
                };
                s.replace_range(start..body_start + rel_end + end_tag.len(), &mat_call);
            } else {
                break;
            }
        }
    }

    // \frac{num}{den} -> (num) / (den)
    while let Some(pos) = s.find("\\frac") {
        let after = pos + 5;
        if let Some((num, after_num)) = take_brace_group(&s, after) {
            if let Some((den, after_den)) = take_brace_group(&s, after_num) {
                let rep = format!("({}) / ({})", latex_to_typst(&num), latex_to_typst(&den));
                s.replace_range(pos..after_den, &rep);
                continue;
            }
        }
        break;
    }

    // \sqrt[n]{x} -> root(n, x) and \sqrt{x} -> sqrt(x)
    while let Some(pos) = s.find("\\sqrt") {
        let after = pos + 5;
        let rest = s[after..].trim_start();
        let ws = s[after..].len() - rest.len();
        if rest.starts_with('[') {
            if let Some(close_br) = rest.find(']') {
                let n = &rest[1..close_br];
                let after_br = after + ws + close_br + 1;
                if let Some((arg, after_arg)) = take_brace_group(&s, after_br) {
                    let rep = format!(
                        "root({}, {})",
                        latex_to_typst(n),
                        latex_to_typst(&arg)
                    );
                    s.replace_range(pos..after_arg, &rep);
                    continue;
                }
            }
        }
        if let Some((arg, after_arg)) = take_brace_group(&s, after) {
            let rep = format!("sqrt({})", latex_to_typst(&arg));
            s.replace_range(pos..after_arg, &rep);
            continue;
        }
        break;
    }

    // \text{...}, \mathrm{...}, \mathbf{...}, \mathbb{...}
    for (cmd, wrap_l, wrap_r) in [
        ("\\text", "\"", "\""),
        ("\\mathrm", "upright(", ")"),
        ("\\mathbf", "bold(", ")"),
        ("\\mathbb", "bb(", ")"),
        ("\\hat", "hat(", ")"),
        ("\\bar", "macron(", ")"),
        ("\\vec", "arrow(", ")"),
        ("\\overline", "overline(", ")"),
    ] {
        while let Some(pos) = s.find(cmd) {
            let after = pos + cmd.len();
            if let Some((arg, after_arg)) = take_brace_group(&s, after) {
                let inner = if cmd == "\\text" {
                    arg
                } else {
                    latex_to_typst(&arg)
                };
                s.replace_range(pos..after_arg, &format!("{wrap_l}{inner}{wrap_r}"));
            } else {
                break;
            }
        }
    }

    // Replace LaTeX commands with Typst equivalents (longest first where prefixes overlap)
    let replacements: &[(&str, &str)] = &[
        ("\\left(", "("),
        ("\\right)", ")"),
        ("\\left[", "["),
        ("\\right]", "]"),
        ("\\left\\{", "{"),
        ("\\right\\}", "}"),
        ("\\left|", "|"),
        ("\\right|", "|"),
        ("\\left.", ""),
        ("\\right.", ""),
        ("\\{", "\\{"),
        ("\\}", "\\}"),
        ("\\iint", "integral.double "),
        ("\\iiint", "integral.triple "),
        ("\\oint", "integral.cont "),
        ("\\int", "integral "),
        ("\\infty", "infinity "),
        ("\\sum", "sum "),
        ("\\prod", "product "),
        ("\\lim", "lim "),
        ("\\pm", "plus.minus "),
        ("\\mp", "minus.plus "),
        ("\\cdot", "dot "),
        ("\\times", "times "),
        ("\\div", "div "),
        ("\\leq", "<= "),
        ("\\le", "<= "),
        ("\\geq", ">= "),
        ("\\ge", ">= "),
        ("\\neq", "!= "),
        ("\\ne", "!= "),
        ("\\approx", "approx "),
        ("\\equiv", "equiv "),
        ("\\propto", "prop "),
        ("\\Rightarrow", "=> "),
        ("\\Leftarrow", "<= "),
        ("\\Leftrightarrow", "<=> "),
        ("\\rightarrow", "-> "),
        ("\\leftarrow", "<- "),
        ("\\to", "-> "),
        ("\\mapsto", "|-> "),
        ("\\forall", "forall "),
        ("\\exists", "exists "),
        ("\\notin", "in.not "),
        ("\\in", "in "),
        ("\\subseteq", "subset.eq "),
        ("\\subset", "subset "),
        ("\\cup", "union "),
        ("\\cap", "sect "),
        ("\\emptyset", "emptyset "),
        ("\\partial", "diff "),
        ("\\nabla", "nabla "),
        ("\\ldots", "dots "),
        ("\\cdots", "dots.c "),
        ("\\dots", "dots "),
        ("\\,", " thin "),
        ("\\;", " med "),
        ("\\:", " med "),
        ("\\quad", " quad "),
        ("\\qquad", " wide "),
        ("\\ ", " "),
        // Greek & standard functions (strip leading backslash)
        ("\\alpha", "alpha "),
        ("\\beta", "beta "),
        ("\\gamma", "gamma "),
        ("\\delta", "delta "),
        ("\\epsilon", "epsilon "),
        ("\\varepsilon", "epsilon.alt "),
        ("\\zeta", "zeta "),
        ("\\eta", "eta "),
        ("\\theta", "theta "),
        ("\\iota", "iota "),
        ("\\kappa", "kappa "),
        ("\\lambda", "lambda "),
        ("\\mu", "mu "),
        ("\\nu", "nu "),
        ("\\xi", "xi "),
        ("\\pi", "pi "),
        ("\\rho", "rho "),
        ("\\sigma", "sigma "),
        ("\\tau", "tau "),
        ("\\upsilon", "upsilon "),
        ("\\phi", "phi "),
        ("\\varphi", "phi.alt "),
        ("\\chi", "chi "),
        ("\\psi", "psi "),
        ("\\omega", "omega "),
        ("\\Gamma", "Gamma "),
        ("\\Delta", "Delta "),
        ("\\Theta", "Theta "),
        ("\\Lambda", "Lambda "),
        ("\\Xi", "Xi "),
        ("\\Pi", "Pi "),
        ("\\Sigma", "Sigma "),
        ("\\Phi", "Phi "),
        ("\\Psi", "Psi "),
        ("\\Omega", "Omega "),
        ("\\sin", "sin "),
        ("\\cos", "cos "),
        ("\\tan", "tan "),
        ("\\log", "log "),
        ("\\ln", "ln "),
        ("\\exp", "exp "),
        ("\\det", "det "),
        ("\\max", "max "),
        ("\\min", "min "),
    ];

    for (from, to) in replacements {
        if s.contains(from) {
            s = s.replace(from, to);
        }
    }

    // Convert LaTeX grouping `{...}` to Typst `(...)` (e.g. `e^{-x^2}` -> `e^(-x^2)`)
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && (chars[i + 1] == '{' || chars[i + 1] == '}') {
            out.push(chars[i + 1]);
            i += 2;
        } else if chars[i] == '{' {
            out.push('(');
            i += 1;
        } else if chars[i] == '}' {
            out.push(')');
            i += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }

    // Insert spaces between adjacent single-letter variables in common LaTeX terms like `4ac` -> `4 a c`, `2a` -> `2 a`, `dx` -> `dif x`
    out = out
        .replace("i pi", "i pi")
        .replace("dx", "dif x")
        .replace("dt", "dif t")
        .replace("dy", "dif y");

    // Separate digit immediately followed by letter (e.g. `2a` -> `2 a`)
    let mut spaced = String::with_capacity(out.len() + 16);
    let mut prev: Option<char> = None;
    for ch in out.chars() {
        if let Some(p) = prev {
            if p.is_ascii_digit() && ch.is_ascii_alphabetic() {
                spaced.push(' ');
            }
        }
        spaced.push(ch);
        prev = Some(ch);
    }

    // In LaTeX, adjacent letters like `ac` or `xy` mean implicit multiplication (`a c`, `x y`),
    // whereas Typst treats multi-letter words as identifiers. Split unknown alphabetic words!
    split_unknown_typst_words(&spaced)
}

fn is_known_typst_ident(word: &str) -> bool {
    matches!(
        word,
        "sqrt"
            | "root"
            | "mat"
            | "delim"
            | "none"
            | "integral"
            | "double"
            | "triple"
            | "cont"
            | "infinity"
            | "sum"
            | "product"
            | "lim"
            | "plus"
            | "minus"
            | "dot"
            | "times"
            | "div"
            | "approx"
            | "equiv"
            | "prop"
            | "forall"
            | "exists"
            | "in"
            | "not"
            | "subset"
            | "eq"
            | "union"
            | "sect"
            | "emptyset"
            | "diff"
            | "dif"
            | "nabla"
            | "dots"
            | "thin"
            | "med"
            | "quad"
            | "wide"
            | "upright"
            | "bold"
            | "bb"
            | "hat"
            | "macron"
            | "arrow"
            | "overline"
            | "alt"
            | "sin"
            | "cos"
            | "tan"
            | "log"
            | "ln"
            | "exp"
            | "det"
            | "max"
            | "min"
            | "alpha"
            | "beta"
            | "gamma"
            | "delta"
            | "epsilon"
            | "zeta"
            | "eta"
            | "theta"
            | "iota"
            | "kappa"
            | "lambda"
            | "mu"
            | "nu"
            | "xi"
            | "pi"
            | "rho"
            | "sigma"
            | "tau"
            | "upsilon"
            | "phi"
            | "chi"
            | "psi"
            | "omega"
            | "Gamma"
            | "Delta"
            | "Theta"
            | "Lambda"
            | "Xi"
            | "Pi"
            | "Sigma"
            | "Phi"
            | "Psi"
            | "Omega"
    )
}

fn split_unknown_typst_words(input: &str) -> String {
    let mut res = String::with_capacity(input.len() + 16);
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_quotes = false;

    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            in_quotes = !in_quotes;
            res.push(c);
            i += 1;
            continue;
        }
        if !in_quotes && c.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if word.len() > 1 && !is_known_typst_ident(&word) {
                for (k, ch) in word.chars().enumerate() {
                    if k > 0 {
                        res.push(' ');
                    }
                    res.push(ch);
                }
            } else {
                res.push_str(&word);
            }
        } else {
            res.push(c);
            i += 1;
        }
    }
    res
}

fn take_brace_group(s: &str, start: usize) -> Option<(String, usize)> {
    let rest = &s[start..];
    let trimmed = rest.trim_start();
    let ws = rest.len() - trimmed.len();
    if !trimmed.starts_with('{') {
        return None;
    }
    let mut depth = 0usize;
    let mut end_rel = None;
    for (idx, ch) in trimmed.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end_rel = Some(idx);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end_rel?;
    let inner = trimmed[1..end].to_string();
    Some((inner, start + ws + end + 1))
}
